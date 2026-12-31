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

/// Synchronizes `Town::garrison_strength` directly to living adult (`16..=60`) `InTown`
/// Watchmen (weight 2) + free able-bodied militia (1 per 3 non-clergy, non-ruler adults).
/// Genuinely drops when levies depart into `ActivityMode::InArmy` and recovers on disband!
pub fn sync_town_garrison_strength(world: &mut SimWorld, town_id: TownId) -> u16 {
    let Some(residents) = world.town(town_id).map(|t| t.residents.clone()) else {
        return 0;
    };
    let mut watchmen: u16 = 0;
    let mut free_adults: u16 = 0;
    for pid in residents {
        let Some(p) = world.person(pid) else {
            continue;
        };
        if !p.alive
            || !(16..=60).contains(&p.age)
            || !matches!(p.activity, ActivityMode::InTown { .. })
            || matches!(p.role, SocialRole::Clergy { .. })
            || crate::titles::is_sitting_ruler(world, pid)
        {
            continue;
        }
        if matches!(
            p.role,
            SocialRole::Commoner {
                work: crate::types::CommonerWork::Watchman
            }
        ) {
            watchmen = watchmen.saturating_add(1);
        } else {
            free_adults = free_adults.saturating_add(1);
        }
    }
    let strength = watchmen
        .saturating_mul(2)
        .saturating_add(free_adults / 3)
        .min(200);
    if let Some(t) = world.town_mut(town_id) {
        t.garrison_strength = strength;
    }
    strength
}

/// Applies the shattered-army rally cooldown (`8` days = 1 season; halved to `4` with `StandingRegiments`).
fn apply_shattered_rally_cooldown(world: &mut SimWorld, realm_id: TitleId) {
    let has_standing = world
        .title(realm_id)
        .and_then(|t| t.capital_town.or(t.town_id))
        .and_then(|tid| world.town(tid))
        .is_some_and(|t| t.known_techs.contains(&TechId::StandingRegiments));
    let cd: u16 = if has_standing { 4 } else { 8 };
    if let Some(ti) = world.title_mut(realm_id) {
        ti.rally_cooldown_days = ti.rally_cooldown_days.max(cd);
    }
}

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

/// Resolves the most specific title in `town_id`'s liege chain (`barony_title -> ... -> top_liege`)
/// that is directly involved in `war`, falling back to `top_liege(world, barony_title)`.
/// Fixes civil-war / vassal-rebellion ownership checks so a rebelling Barony or Duchy is never
/// misclassified as belonging to its enemy overlord!
pub fn town_war_belligerent(world: &SimWorld, war: &War, town_id: TownId) -> TitleId {
    let Some(barony) = world.town(town_id).map(|t| t.barony_title) else {
        return TitleId(0);
    };
    let mut cur = barony;
    for _ in 0..8 {
        if war.involves(cur) {
            return cur;
        }
        if let Some(liege) = world.title(cur).and_then(|t| t.de_facto_liege) {
            if liege == cur {
                break;
            }
            cur = liege;
        } else {
            break;
        }
    }
    crate::titles::top_liege(world, barony)
}

/// Evaluates whether `town_id` is currently held by an enemy of `realm_id` in `war`:
/// returns `(held_by_enemy, is_liberation)`:
/// - Enemy-owned town not occupied by our side -> `(true, false)`
/// - Friendly/allied-owned town currently occupied by an opposing realm -> `(true, true)` (**Liberation Assault!**)
/// - Otherwise (friendly unoccupied or already occupied by our side) -> `(false, false)`
pub fn is_town_held_by_enemy(
    world: &SimWorld,
    war: &War,
    realm_id: TitleId,
    town_id: TownId,
) -> (bool, bool) {
    let Some(t) = world.town(town_id) else {
        return (false, false);
    };
    if !t.alive {
        return (false, false);
    }
    let owner_b = town_war_belligerent(world, war, town_id);
    let is_occupied = war.occupied_towns.contains(&town_id);
    let occ_by_opposing = is_occupied
        && war
            .occupied_by
            .get(&town_id)
            .is_none_or(|&occ| war.is_opposing(realm_id, occ));
    let occ_by_friendly = is_occupied && !occ_by_opposing;

    if war.is_opposing(realm_id, owner_b) {
        if occ_by_friendly {
            (false, false)
        } else {
            (true, false)
        }
    } else if owner_b == realm_id || war.involves(owner_b) {
        if occ_by_opposing {
            (true, true)
        } else {
            (false, false)
        }
    } else {
        (false, false)
    }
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

    let has_smithy = world.town(town_id).is_some_and(|t| {
        t.buildings.iter().any(|bid| {
            world
                .buildings
                .get(bid.index())
                .is_some_and(|b| b.kind == BuildingKind::Smithy)
        })
    });
    let has_mythic_forge = crate::mystic::town_has_site_kind(world, town_id, SiteKind::ObsidianForge)
        || crate::mystic::town_has_site_kind(world, town_id, SiteKind::FallenStar);

    let desired = if has_field_artillery
        && has_smithy
        && (iron_or_arms >= 4 || has_mythic_forge)
        && treasury >= if has_mythic_forge { 190 } else { 260 }
    {
        GearTier::T5RoyalArtillery
    } else if has_pike_and_shot
        && has_smithy
        && (iron_or_arms >= 3 || has_mythic_forge)
        && treasury >= if has_mythic_forge { 130 } else { 180 }
    {
        GearTier::T4PikeAndShot
    } else if has_steel
        && has_smithy
        && (iron_or_arms >= 2 || has_mythic_forge)
        && treasury >= if has_mythic_forge { 90 } else { 120 }
    {
        GearTier::Tier3
    } else if has_metallurgy
        && (has_smithy || iron_or_arms >= 2 || has_mythic_forge)
        && (iron_or_arms >= 1 || has_mythic_forge)
        && treasury >= if has_mythic_forge { 40 } else { 60 }
    {
        GearTier::Tier2
    } else if has_palisades_or_pottery && treasury >= 30 {
        GearTier::Tier1
    } else {
        GearTier::Tier0
    };

    // Enforce strict tech ceilings AND gradual organic degradation only on genuine bankruptcy + iron starvation.
    let tech_violated = (cur_tier == GearTier::T5RoyalArtillery && !has_field_artillery)
        || (cur_tier >= GearTier::T4PikeAndShot && !has_pike_and_shot)
        || (cur_tier >= GearTier::Tier3 && !has_steel)
        || (cur_tier >= GearTier::Tier2 && !has_metallurgy);

    let final_tier = if desired > cur_tier || tech_violated {
        desired
    } else if treasury < 10 && (cur_tier >= GearTier::Tier2 && iron_or_arms == 0 && !has_mythic_forge) {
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

    // Commander leadership + traits + mythic bonuses + cultural combat tradition!
    let mut cmd_pct = commander_bonus_pct(world, army.commander, army.realm_id);
    if let Some(cap) = world
        .title(army.realm_id)
        .and_then(|t| t.capital_town.or(t.town_id))
    {
        cmd_pct += crate::culture_faith::tradition_combat_bonus_pct(world, cap);
    }
    // Terrain & 3-pillar composition synergy + HighlandClan rugged-terrain mastery!
    let mut terrain_pct = composition_terrain_bonus_pct(army.composition, terrain, wall_tier);
    let is_clan = world
        .title(army.realm_id)
        .is_some_and(|t| t.government == GovernmentForm::HighlandClan);
    if is_clan
        && matches!(
            terrain,
            TerrainKind::Hills
                | TerrainKind::MountainPass
                | TerrainKind::Forest
                | TerrainKind::DenseDeepwoods
                | TerrainKind::Steppe
                | TerrainKind::Savanna
                | TerrainKind::Taiga
                | TerrainKind::Tundra
        )
    {
        terrain_pct += 15;
    }
    // Morale factor (0.65..1.05).
    let morale_mult = 0.65 + 0.40 * (army.morale as f32 / 100.0);
    let total_mult = (1.0 + (cmd_pct + terrain_pct) as f32 / 100.0).max(0.4) * morale_mult;

    ((base_power * total_mult * 10.0).round() as u32).max(10)
}

fn commander_bonus_pct(world: &SimWorld, commander: Option<PersonId>, realm_id: TitleId) -> i32 {
    let mut bonus = crate::mystic::commander_battle_bonus_pct(world, commander, realm_id)
        + crate::politics::council_seat_bonus_pct(
            world,
            realm_id,
            crate::types::CouncilSeat::Marshal,
        );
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
        TerrainKind::Plains
        | TerrainKind::Steppe
        | TerrainKind::Savanna
        | TerrainKind::FertileFloodplain => (cav_pct * 25) / 100,
        TerrainKind::Forest
        | TerrainKind::DenseDeepwoods
        | TerrainKind::Jungle
        | TerrainKind::Hills
        | TerrainKind::MountainPass => (arc_pct * 22) / 100 - (cav_pct * 15) / 100,
        TerrainKind::Taiga => (arc_pct * 16) / 100 - (cav_pct * 8) / 100,
        TerrainKind::River | TerrainKind::Marsh => (inf_pct * 16) / 100 - (cav_pct * 15) / 100,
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
            let allow_sea = world.towns.iter().any(|t| {
                t.alive
                    && t.has_ocean_access
                    && t.dock_tier > 0
                    && t.known_techs.contains(&TechId::Sailing)
                    && crate::titles::top_liege(world, t.barony_title) == atk_top
            });
            let interactable =
                crate::diplomacy::can_towns_interact(world, ac, dc, allow_sea, true) || {
                    // Never spuriously reject reachable same-landmass realms (e.g., border towns
                    // or same-landmass neighbors before full capital-to-capital scouting)!
                    let (a_opt, b_opt) = (world.town(ac), world.town(dc));
                    let same_lm_local = match (a_opt, b_opt) {
                        (Some(a), Some(b)) if a.alive && b.alive => {
                            let same_lm = a.landmass_id == b.landmass_id;
                            let shares_edge = world.town_edges.iter().any(|e| {
                                (e.a == ac && e.b == dc) || (e.b == ac && e.a == dc)
                            });
                            same_lm
                                && (a.known_towns.contains(&dc)
                                    || (world.clock.year <= 2 && a.landmass_id != 0)
                                    || (shares_edge && a.known_towns.contains(&dc)))
                        }
                        _ => false,
                    };
                    let any_border_pair = !same_lm_local
                        && world.towns.iter().any(|at| {
                            at.alive
                                && crate::titles::top_liege(world, at.barony_title) == atk_top
                                && world.towns.iter().any(|dt| {
                                    dt.alive
                                        && crate::titles::top_liege(world, dt.barony_title)
                                            == def_top
                                        && crate::diplomacy::can_towns_interact(
                                            world, at.id, dt.id, allow_sea, true,
                                        )
                                })
                        });
                    same_lm_local || any_border_pair
                };
            if !interactable {
                return Err(
                    "Target realm is unknown or unreachable (requires a port for overseas war)."
                        .to_string(),
                );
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
                    let also_def_ally = pacts_snapshot.iter().any(|dp| {
                        matches!(dp.kind, PactKind::Alliance | PactKind::DefensivePact)
                            && ((dp.realm_a == eff_def && dp.realm_b == ally)
                                || (dp.realm_b == eff_def && dp.realm_a == ally))
                    });
                    if ally_top == ally
                        && ally != eff_atk
                        && ally != eff_def
                        && !also_def_ally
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
        origin_chronicle_id: None,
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

    let ally_note = if !allies_atk.is_empty() || !allies_def.is_empty() {
        format!(
            " ({} allied realms answered the call to arms)",
            allies_atk.len() + allies_def.len()
        )
    } else {
        String::new()
    };

    let origin_cid = crate::chronicle::log_chronicle(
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
    if let Some(w) = world.active_wars.iter_mut().find(|w| w.id == war_id) {
        w.origin_chronicle_id = Some(origin_cid);
    }

    // Muster pooled multi-town armies for primary belligerents AND all participating allies!
    for &r in &atk_side {
        let _ = muster_realm_army(world, r, war_id, resolved_target);
    }
    for &r in &def_side {
        let def_target = world.title(eff_atk).and_then(|t| t.capital_town.or(t.town_id));
        let _ = muster_realm_army(world, r, war_id, def_target);
    }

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
    // If this realm already fields an active army in `war_id`, reuse & retarget it cleanly
    // instead of returning `None` when towns have already sent their levies (`declare_war` + follow-up muster)!
    let existing_army_id = world.armies.iter().find_map(|a| {
        (a.active && a.realm_id == realm_id && a.war_id == war_id && !a.soldiers.is_empty())
            .then_some(a.id)
    });
    if let Some(aid) = existing_army_id {
        if let Some(tgt) = target_town {
            let tgt_tile = world.town(tgt).map(|t| t.center);
            if let Some(a) = world.armies.get_mut(aid.index()) {
                a.target_town = Some(tgt);
                if let Some(tt) = tgt_tile {
                    a.target_tile = tt;
                    a.path.clear();
                }
            }
        }
        return Some(aid);
    }

    // Collect all living towns owing allegiance to `realm_id` that are NOT fighting on the opposite side.
    let war_snapshot = world.active_wars.iter().find(|w| w.id == war_id).cloned();
    let is_liberation_muster = target_town
        .zip(war_snapshot.as_ref())
        .is_some_and(|(tgt, w)| is_town_held_by_enemy(world, w, realm_id, tgt).1);

    // Respect shattered-army rally cooldown (`Title.rally_cooldown_days`), except for an urgent
    // liberation muster to recapture the realm's own enemy-occupied town!
    if !is_liberation_muster
        && world
            .title(realm_id)
            .is_some_and(|t| t.rally_cooldown_days > 0)
    {
        return None;
    }

    let realm_towns: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| {
            if !t.alive {
                return false;
            }
            if let Some(ref war) = war_snapshot {
                let b = town_war_belligerent(world, war, t.id);
                if war.is_opposing(realm_id, b) {
                    return false;
                }
                if b == realm_id {
                    return true;
                }
                // Walk liege chain up to check if `realm_id` is an ancestor without crossing an opposing rebel title.
                let mut cur = t.barony_title;
                for _ in 0..8 {
                    if cur == realm_id {
                        return true;
                    }
                    if war.is_opposing(realm_id, cur) {
                        return false;
                    }
                    if let Some(liege) = world.title(cur).and_then(|ti| ti.de_facto_liege) {
                        if liege == cur {
                            break;
                        }
                        cur = liege;
                    } else {
                        break;
                    }
                }
                false
            } else {
                let barony = t.barony_title;
                barony == realm_id
                    || crate::titles::top_liege(world, barony) == realm_id
                    || world
                        .title(barony)
                        .is_some_and(|ti| ti.de_facto_liege == Some(realm_id))
            }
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
    let mut mounted_by_town: Vec<(TownId, u32)> = Vec::new();
    let mut town_levy_batches: Vec<(TownId, Vec<PersonId>, GearTier)> = Vec::new();
    let mut total_horses_mounted: u16 = 0;

    for &tid in &realm_towns {
        let Some(town) = world.town(tid) else {
            continue;
        };
        if town.known_techs.contains(&TechId::Siegecraft)
            || town.known_techs.contains(&TechId::Blackpowder)
        {
            // Siege engines also require physical timber & iron reserves when mustering!
            if town.stockpiles[GoodKind::Timber as usize] >= 4
                && town.stockpiles[GoodKind::IronOre as usize] >= 2
            {
                has_siege_engines = true;
            }
        }
        let is_crown = crate::titles::is_crown_domain(world, tid);
        let contract_bp = if is_crown {
            10_000u32
        } else {
            let mut bp = 6_500u32;
            let mut cur_t = town.barony_title;
            for _ in 0..4 {
                if let Some(ti) = world.title(cur_t) {
                    if let Some(c) = &ti.vassal_contract {
                        bp = c.levy.levy_share_bp();
                        break;
                    }
                    if let Some(next) = ti.de_facto_liege {
                        if next == realm_id {
                            break;
                        }
                        cur_t = next;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            bp
        };

        let threatened = is_liberation_muster
            || town.under_siege.is_some()
            || target_town == Some(tid)
            || world.active_wars.iter().any(|w| {
                w.id == war_id
                    && (w.target_town == Some(tid) || w.occupied_towns.contains(&tid))
            });
        let mut eligible: Vec<PersonId> = town
            .residents
            .iter()
            .copied()
            .filter(|&pid| {
                Some(pid) != world.inhabited_person
                    && world.person(pid).is_some_and(|p| {
                        let available = matches!(p.activity, ActivityMode::InTown { .. })
                            || (is_liberation_muster
                                && matches!(
                                    &p.activity,
                                    ActivityMode::InFieldMission { mission } if mission.returning_home
                                ));
                        p.alive
                            && (16..=60).contains(&p.age)
                            && available
                            && !matches!(p.role, SocialRole::Clergy { .. })
                            && !crate::titles::is_sitting_ruler(world, pid)
                    })
            })
            .collect();

        // Sort eligible deterministically: Knights first, then highest combat skill, then id!
        eligible.sort_by_key(|&pid| {
            let (is_k, combat) = world
                .person(pid)
                .map(|p| (p.is_knight, p.skills.combat))
                .unwrap_or((false, 0));
            (std::cmp::Reverse(is_k), std::cmp::Reverse(combat), pid)
        });

        // Proportional realm levies scaled by feudal tier (Barony <= 10, Duchy <= 15, Kingdom <= 20, Empire <= 26 per town!)
        let realm_tier = world
            .title(realm_id)
            .map(|t| t.tier)
            .unwrap_or(TitleTier::Barony);
        let per_town_cap: u32 = match realm_tier {
            TitleTier::Barony => 10,
            TitleTier::Duchy => 15,
            TitleTier::Kingdom => 20,
            TitleTier::Empire => 26,
        };
        let min_floor: u32 = match realm_tier {
            TitleTier::Kingdom | TitleTier::Empire if max_levy_floor(eligible.len(), threatened) >= 4 => 4,
            TitleTier::Duchy if max_levy_floor(eligible.len(), threatened) >= 3 => 3,
            _ => 2,
        };
        let reserve = if eligible.len() <= 2 {
            0
        } else if eligible.len() <= 3 {
            1
        } else if threatened || eligible.len() <= 6 {
            2
        } else {
            4
        };
        let max_levy = eligible.len().saturating_sub(reserve);
        let control_pct = (town.control as u32).clamp(25, 100);
        let target_count = (((max_levy as u32 * 65 * contract_bp) / 1_000_000) * control_pct / 100)
            .max(min_floor.min(max_levy as u32))
            .min(max_levy as u32)
            .min(per_town_cap) as usize;

        if target_count == 0 {
            continue;
        }

        let mut avail_horses = town.stockpiles[GoodKind::Horses as usize];
        let mut horses_used = 0u32;
        let gov = world
            .title(crate::titles::top_liege(world, town.barony_title))
            .map(|ti| ti.government)
            .unwrap_or(GovernmentForm::FeudalMonarchy);
        let town_gear = town.gear_tier;
        let arms_avail = town.stockpiles[GoodKind::Arms as usize];
        let effective_town_gear = if town_gear >= GearTier::Tier2 && arms_avail == 0 {
            GearTier::Tier1
        } else {
            town_gear
        };

        source_towns.insert(tid);
        let mut batch_soldiers: Vec<PersonId> = Vec::with_capacity(target_count);
        for &pid in eligible.iter().take(target_count) {
            soldiers.push(pid);
            batch_soldiers.push(pid);
            gear_sum += effective_town_gear as u32;
            let (is_knight, role, combat) = world
                .person(pid)
                .map(|p| (p.is_knight, p.role, p.skills.combat))
                .unwrap_or((
                    false,
                    SocialRole::Commoner {
                        work: crate::types::CommonerWork::Laborer,
                    },
                    0,
                ));
            let want_mount = is_knight || combat >= 40 || horses_used * 3 < batch_soldiers.len() as u32;
            if want_mount && avail_horses > 0 {
                avail_horses -= 1;
                horses_used += 1;
                comp.cavalry += 1;
            } else if is_skirmisher_role(role, gov) {
                comp.archers_marines += 1;
            } else {
                comp.infantry += 1;
            }
        }
        if horses_used > 0 {
            mounted_by_town.push((tid, horses_used));
        }
        town_levy_batches.push((tid, batch_soldiers, effective_town_gear));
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
    // Strictly back any mounted knight with a real horse from town stock; otherwise fight dismounted!
    let war_is_holy = world
        .active_wars
        .iter()
        .find(|w| w.id == war_id)
        .is_some_and(|w| w.war_type == WarType::HolyWar);
    let mut extra_horse_claims: Vec<(TownId, u32)> = Vec::new();
    let remaining_horses_in = |world: &SimWorld, tid: TownId, extra: &[(TownId, u32)]| -> u32 {
        let base = world
            .town(tid)
            .map(|t| t.stockpiles[GoodKind::Horses as usize])
            .unwrap_or(0);
        let planned_main: u32 = mounted_by_town
            .iter()
            .filter(|&&(t, _)| t == tid)
            .map(|&(_, c)| c)
            .sum();
        let planned_extra: u32 = extra
            .iter()
            .filter(|&&(t, _)| t == tid)
            .map(|&(_, c)| c)
            .sum();
        base.saturating_sub(planned_main.saturating_add(planned_extra))
    };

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
                    gear_sum += 2;
                    let mount_town = world
                        .person(pid)
                        .map(|p| p.home_town)
                        .filter(|&ht| remaining_horses_in(world, ht, &extra_horse_claims) > 0)
                        .or_else(|| {
                            (remaining_horses_in(world, rally_town, &extra_horse_claims) > 0)
                                .then_some(rally_town)
                        });
                    if let Some(mt) = mount_town {
                        extra_horse_claims.push((mt, 1));
                        comp.cavalry += 1;
                    } else {
                        comp.infantry += 1;
                    }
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
            let mount_town = world
                .person(cmd)
                .map(|p| p.home_town)
                .filter(|&ht| remaining_horses_in(world, ht, &extra_horse_claims) > 0)
                .or_else(|| {
                    (remaining_horses_in(world, rally_town, &extra_horse_claims) > 0)
                        .then_some(rally_town)
                });
            if let Some(mt) = mount_town {
                extra_horse_claims.push((mt, 1));
                comp.cavalry += 1;
            } else {
                comp.infantry += 1;
            }
        }
    }

    // Commit real muster costs ONLY now that the army is confirmed:
    // 1-2 Grain/Bread per soldier, 1 Arms per 2 soldiers for Tier2+, and conserved 1g mobilization purse!
    for (tid, batch, eff_gear) in &town_levy_batches {
        let cnt = batch.len() as u32;
        let food_need = if *eff_gear >= GearTier::Tier2 {
            cnt.saturating_mul(2)
        } else {
            cnt
        };
        let arms_need = if *eff_gear >= GearTier::Tier2 {
            cnt.div_ceil(2)
        } else {
            0
        };
        if let Some(tm) = world.town_mut(*tid) {
            let mut rem_food = food_need;
            let take_grain = rem_food.min(tm.stockpiles[GoodKind::Grain as usize]);
            tm.stockpiles[GoodKind::Grain as usize] -= take_grain;
            rem_food -= take_grain;
            let take_bread = rem_food.min(tm.stockpiles[GoodKind::Bread as usize]);
            tm.stockpiles[GoodKind::Bread as usize] -= take_bread;
            rem_food -= take_bread;
            if rem_food > 0 {
                let take_gran = rem_food.min(tm.granary_food.saturating_sub(6));
                tm.granary_food -= take_gran;
            }
            if arms_need > 0 {
                let take_arms = arms_need.min(tm.stockpiles[GoodKind::Arms as usize]);
                tm.stockpiles[GoodKind::Arms as usize] -= take_arms;
            }
        }
        // Conserved mobilization purse (1g/soldier, capped at 25% of town treasury, 0g drift!).
        let purse_budget = world.town(*tid).map(|t| t.treasury / 4).unwrap_or(0);
        let pay_each = purse_budget.min(cnt);
        for &pid in batch.iter().take(pay_each as usize) {
            let _ = crate::economy::transfer_person_town_gold(world, pid, *tid, 1, false);
        }
    }

    // Commit exact horse deductions ONLY now that the army is confirmed (`Army.horses_mounted`).
    for (tid, qty) in mounted_by_town.into_iter().chain(extra_horse_claims) {
        if qty == 0 {
            continue;
        }
        if let Some(tm) = world.town_mut(tid) {
            let deducted = qty.min(tm.stockpiles[GoodKind::Horses as usize]);
            tm.stockpiles[GoodKind::Horses as usize] -= deducted;
            total_horses_mounted =
                total_horses_mounted.saturating_add(deducted.min(u16::MAX as u32) as u16);
        }
    }
    // Guarantee composition.cavalry never exceeds actually deducted mounts!
    if comp.cavalry > total_horses_mounted {
        let excess = comp.cavalry - total_horses_mounted;
        comp.cavalry = total_horses_mounted;
        comp.infantry = comp.infantry.saturating_add(excess);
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
    // Synchronize resident-tied garrison strength immediately after levies leave town!
    for &tid in &source_towns {
        sync_town_garrison_strength(world, tid);
    }

    let mut start_morale = 85u8;
    // Regional Struggle `Hostility` phase boosts regional levy morale (+15%)!
    let rally_region = world.tile(rally_tile.0, rally_tile.1).region_id;
    if crate::struggles::active_struggle_phase_for_region(world, rally_region)
        == Some(crate::types::StrugglePhase::Hostility)
    {
        start_morale = start_morale.saturating_add(15).min(100);
    }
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
        retreat_phases: 0,
        battle_cooldown_phases: 0,
        engaged_with: None,
        battle_phase: 0,
        horses_mounted: total_horses_mounted,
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
    let war_origin = world
        .active_wars
        .iter()
        .find(|w| w.id == war_id)
        .and_then(|w| w.origin_chronicle_id);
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
        war_origin,
    );

    Some(army_id)
}

#[inline]
fn is_skirmisher_role(role: SocialRole, gov: GovernmentForm) -> bool {
    matches!(
        role,
        SocialRole::Commoner {
            work: crate::types::CommonerWork::Watchman
                | crate::types::CommonerWork::Woodcutter
                | crate::types::CommonerWork::Fisher
                | crate::types::CommonerWork::Sailor
        }
    ) || matches!(
        gov,
        GovernmentForm::HighlandClan | GovernmentForm::MaritimeRepublic
    )
}

/// Per-phase army movement, field camps & foraging, winter/pass attrition, amphibious embarkation,
/// allied siege relief, and 2-Phase Clash -> Rout/Pursuit battles!
pub fn step_phase_armies(world: &mut SimWorld) {
    let phase = world.clock.phase;
    // Fast daily invariant guard on Dawn: zero truce-during-war, tick rally cooldowns, & zero dead/imprisoned faction holders!
    if phase == crate::types::DayPhase::Dawn {
        for ti in &mut world.titles {
            if ti.rally_cooldown_days > 0 {
                ti.rally_cooldown_days -= 1;
            }
        }
        reconcile_war_truce_and_prisoner_factions(world);
        // Every 2 days, ensure active war belligerents (especially besieged defenders!) muster an army promptly.
        if world.clock.total_days.is_multiple_of(2) && !world.active_wars.is_empty() {
            let active_armies = &world.armies[world.first_active_army.min(world.armies.len())..];
            let mut urgent_musters: Vec<(TitleId, WarId, Option<TownId>)> = Vec::new();
            for w in &world.active_wars {
                if let Some(&atk) = w.attackers.first() {
                    if !active_armies
                        .iter()
                        .any(|a| a.active && a.war_id == w.id && w.is_attacker_side(a.realm_id))
                    {
                        urgent_musters.push((atk, w.id, w.target_town));
                    }
                }
                if let Some(&def) = w.defenders.first() {
                    if !active_armies
                        .iter()
                        .any(|a| a.active && a.war_id == w.id && w.is_defender_side(a.realm_id))
                    {
                        urgent_musters.push((def, w.id, None));
                    }
                }
            }
            for (rid, wid, tgt) in urgent_musters {
                let _ = muster_realm_army(world, rid, wid, tgt);
            }
        }
    }
    if world.active_wars.is_empty() {
        sync_field_battle_scenes(world);
        return;
    }
    let is_winter = world.clock.season == Season::Winter;
    let is_blizzard = world.climate.global_weather == WeatherKind::Blizzard;

    let army_count = world.armies.len();
    let start_ai = world.first_active_army.min(army_count);
    for ai in start_ai..army_count {
        let army_id = ArmyId(ai as u32);
        let (active, war_id, realm_id, embarked) = {
            let a = &world.armies[ai];
            (a.active, a.war_id, a.realm_id, a.embarked_ship)
        };
        if !active {
            continue;
        }

        // Prune any dead soldiers cleanly (`orphaned_dangling_ids == 0`) & keep composition exact!
        let needs_prune = world.armies[ai]
            .soldiers
            .iter()
            .any(|&pid| !world.person(pid).is_some_and(|p| p.alive))
            || world.armies[ai].composition.total() as usize != world.armies[ai].soldiers.len();
        if needs_prune {
            let living: Vec<PersonId> = world.armies[ai]
                .soldiers
                .iter()
                .copied()
                .filter(|&pid| world.person(pid).is_some_and(|p| p.alive))
                .collect();
            world.armies[ai].horses_mounted = world.armies[ai]
                .horses_mounted
                .min(living.len().min(u16::MAX as usize) as u16);
            let synced_comp = compute_army_composition(world, &living);
            world.armies[ai].soldiers = living;
            world.armies[ai].composition = synced_comp;
        }

        if world.armies[ai].retreat_phases > 0 {
            world.armies[ai].retreat_phases -= 1;
        }
        if world.armies[ai].battle_cooldown_phases > 0 {
            world.armies[ai].battle_cooldown_phases -= 1;
        }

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

        // Validate any ongoing multi-phase battle engagement; clear cleanly if foe fled/disbanded
        if let Some(opp_id) = world.armies[ai].engaged_with {
            let opp_valid = world.armies.get(opp_id.index()).is_some_and(|o| {
                o.active
                    && !o.soldiers.is_empty()
                    && o.embarked_ship.is_none()
                    && o.war_id == war_id
                    && crate::travel::chebyshev_dist(o.tile, cur_tile) <= 4
            });
            if !opp_valid {
                world.armies[ai].engaged_with = None;
                world.armies[ai].battle_phase = 0;
                clear_field_battle_scene_near(world, cur_tile);
            }
        }

        // Night: pitch visible Field Camp away from friendly towns (`army_field_camps > 0`)!
        if phase == crate::types::DayPhase::Night {
            if let Some(opp_id) = world.armies[ai].engaged_with {
                world.armies[ai].stuck_phases = 0;
                // Keep active fight cloud synced through the night while armies remain locked in battle!
                if army_id.0 <= opp_id.0 || opp_id.index() < start_ai {
                    let ph_lbl = match world.armies[ai].battle_phase {
                        1 => "Skirmish",
                        2 => "Main Clash",
                        _ => "Rout & Pursuit",
                    };
                    push_battle_phase_scene(world, army_id, opp_id, ph_lbl);
                }
                continue;
            }
            let war_ref = world.active_wars.iter().find(|w| w.id == war_id).cloned();
            let away_from_home = !world.towns.iter().any(|t| {
                t.alive
                    && crate::travel::chebyshev_dist(t.center, cur_tile) <= 3
                    && war_ref.as_ref().map_or_else(
                        || crate::titles::top_liege(world, t.barony_title) == realm_id,
                        |w| town_war_belligerent(world, w, t.id) == realm_id,
                    )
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

        // Dawn: strike camp, friendly supply-line resupply vs deep scorched-earth foraging (`E-8`) & winter attrition!
        if phase == crate::types::DayPhase::Dawn {
            world.armies[ai].camped_tonight = false;
            let on_good_road = matches!(
                world.tile(cur_tile.0, cur_tile.1).road,
                RoadTier::Cobble | RoadTier::PavedHighway
            );
            let supply_range: u16 = if on_good_road { 10 } else { 6 };
            let supply_depot = world.active_wars.iter().find(|w| w.id == war_id).and_then(|war| {
                world
                    .towns
                    .iter()
                    .filter(|t| {
                        t.alive
                            && t.under_siege.is_none()
                            && crate::travel::chebyshev_dist(t.center, cur_tile) <= supply_range
                            && (t.granary_food
                                + t.stockpiles[GoodKind::Grain as usize]
                                + t.stockpiles[GoodKind::Bread as usize])
                                >= 18
                    })
                    .find(|t| {
                        let owner_b = town_war_belligerent(world, war, t.id);
                        !war.is_opposing(realm_id, owner_b)
                            && (owner_b == realm_id || war.involves(owner_b))
                            && !war.occupied_towns.contains(&t.id)
                    })
                    .map(|t| t.id)
            });

            if let Some(depot_id) = supply_depot {
                // Friendly supply line: rapid resupply & morale recovery without scorched-earth damage!
                if world.armies[ai].rations_days < 20 {
                    if let Some(dt) = world.town_mut(depot_id) {
                        let draw = 2u32.min(dt.stockpiles[GoodKind::Grain as usize].saturating_sub(10));
                        if draw > 0 {
                            dt.stockpiles[GoodKind::Grain as usize] -= draw;
                        } else {
                            let draw_b = 2u32.min(dt.stockpiles[GoodKind::Bread as usize].saturating_sub(10));
                            dt.stockpiles[GoodKind::Bread as usize] -= draw_b;
                        }
                    }
                    world.armies[ai].rations_days =
                        world.armies[ai].rations_days.saturating_add(8).min(24);
                    world.armies[ai].morale = world.armies[ai].morale.saturating_add(4).min(100);
                }
            } else {
                // Check friendly coastal sea-supply support (friendly unblockaded ocean port or friendly ship offshore <= 4 tiles)
                let has_sea_supply = world.ships[world.first_active_ship.min(world.ships.len())..]
                    .iter()
                    .any(|s| {
                        s.active
                            && s.realm_id == Some(realm_id)
                            && crate::travel::chebyshev_dist(s.tile, cur_tile) <= 4
                    });
                if has_sea_supply && world.armies[ai].rations_days < 16 {
                    world.armies[ai].rations_days =
                        world.armies[ai].rations_days.saturating_add(5).min(20);
                } else if world.armies[ai].rations_days <= 8 {
                    // Depleting campaign tile foraging: ~25-30 days strips local radius down to floor fertility (<= 12) -> 0 yield!
                    let tidx = world.tile_idx(cur_tile.0, cur_tile.1);
                    let (terrain, tile_fert, tile_owner) = (
                        world.tiles[tidx].terrain,
                        world.tiles[tidx].fertility,
                        world.tiles[tidx].owner_town,
                    );
                    if tile_fert > 12 {
                        let mut forage_yield: u16 = match terrain {
                            TerrainKind::FertileFloodplain
                            | TerrainKind::Plains
                            | TerrainKind::Forest
                            | TerrainKind::Savanna => 6,
                            TerrainKind::Steppe
                            | TerrainKind::Hills
                            | TerrainKind::Oasis
                            | TerrainKind::Jungle => 4,
                            TerrainKind::Taiga | TerrainKind::Tundra | TerrainKind::Desert => 2,
                            _ => 3,
                        };
                        if tile_fert >= 65 {
                            forage_yield = forage_yield.saturating_add(1);
                        }
                        let winter_cut: u16 = if is_winter { 2 } else { 0 };
                        // Strip local tile & immediate radius-1 tiles so lingering armies exhaust forage in ~25-30 days!
                        world.tiles[tidx].fertility =
                            world.tiles[tidx].fertility.saturating_sub(7).max(12);
                        for (dx, dy) in [(-1i32, 0), (1, 0), (0, -1), (0, 1)] {
                            let nx = cur_tile.0 as i32 + dx;
                            let ny = cur_tile.1 as i32 + dy;
                            if world.in_bounds(nx, ny) {
                                let nidx = world.tile_idx(nx as u16, ny as u16);
                                if world.tiles[nidx].fertility > 12 {
                                    world.tiles[nidx].fertility =
                                        world.tiles[nidx].fertility.saturating_sub(3).max(12);
                                }
                            }
                        }
                        if let Some(etid) = tile_owner {
                            let is_enemy_land = world
                                .active_wars
                                .iter()
                                .find(|w| w.id == war_id)
                                .is_some_and(|w| {
                                    let eb = town_war_belligerent(world, w, etid);
                                    w.is_opposing(realm_id, eb)
                                });
                            if is_enemy_land {
                                if let Some(et) = world.town_mut(etid) {
                                    et.unrest = et.unrest.saturating_add(3).min(100);
                                    et.war_scar_seasons = et.war_scar_seasons.max(2);
                                    let plunder_grain =
                                        2u32.min(et.stockpiles[GoodKind::Grain as usize]);
                                    if plunder_grain > 0 {
                                        et.stockpiles[GoodKind::Grain as usize] -= plunder_grain;
                                        forage_yield = forage_yield.saturating_add(1);
                                    }
                                }
                            }
                        }
                        world.armies[ai].rations_days = world.armies[ai]
                            .rations_days
                            .saturating_add(forage_yield.saturating_sub(winter_cut).max(1))
                            .min(18);
                        world.counters.army_forages =
                            world.counters.army_forages.saturating_add(1);
                    }
                }
            }

            // Seasonal & Biome Campaigning: Winter (MountainPass/Tundra/Taiga) & Summer (Desert) + starvation/dysentery!
            let terrain = world.tile(cur_tile.0, cur_tile.1).terrain;
            let is_summer = world.clock.season == Season::Summer;
            let harsh_biome = (is_winter
                && (matches!(
                    terrain,
                    TerrainKind::MountainPass | TerrainKind::Tundra | TerrainKind::Taiga
                ) || is_blizzard))
                || (is_summer && terrain == TerrainKind::Desert);
            if harsh_biome && supply_depot.is_none() && world.armies[ai].rations_days > 0 {
                // Harsh climates burn extra rations!
                world.armies[ai].rations_days = world.armies[ai].rations_days.saturating_sub(1);
            }
            if supply_depot.is_none()
                && ((harsh_biome && world.armies[ai].rations_days <= 4)
                    || world.armies[ai].rations_days == 0)
            {
                world.armies[ai].morale = world.armies[ai].morale.saturating_sub(6).max(15);
                if world.armies[ai].soldiers.len() > 3 && world.rng.chance_pct(18) {
                    let cause = if world.armies[ai].rations_days == 0 {
                        DeathCause::SiegeStarvation
                    } else {
                        DeathCause::WinterExposure
                    };
                    if let Some(victim) = world.armies[ai].soldiers.last().copied() {
                        if Some(victim) != world.inhabited_person {
                            crate::people::on_person_died(world, victim, cause);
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

        // Advance ongoing 3-phase battle (1: Skirmish -> 2: Main Clash -> 3: Rout & Pursuit -> Resolution)!
        if let Some(opp_id) = world.armies[ai].engaged_with {
            world.armies[ai].stuck_phases = 0;
            // Only the lower-index army advances the shared phase each tick (prevents double-stepping!)
            if army_id.0 > opp_id.0 && opp_id.index() >= start_ai {
                continue;
            }
            let cur_bp = world.armies[ai].battle_phase;
            if cur_bp < 2 {
                // Phase 2: Main Clash — heavy shock, morale pressure & synchronized FieldClash sparks!
                if let Some(a) = world.armies.get_mut(army_id.index()) {
                    a.battle_phase = 2;
                    a.morale = a.morale.saturating_sub(6).max(20);
                }
                if let Some(b) = world.armies.get_mut(opp_id.index()) {
                    b.battle_phase = 2;
                    b.morale = b.morale.saturating_sub(6).max(20);
                }
                push_battle_phase_scene(world, army_id, opp_id, "Main Clash");
            } else if cur_bp == 2 {
                // Phase 3: Rout & Pursuit — breaking lines & pursuit pressure before final resolution!
                if let Some(a) = world.armies.get_mut(army_id.index()) {
                    a.battle_phase = 3;
                    a.morale = a.morale.saturating_sub(5).max(15);
                }
                if let Some(b) = world.armies.get_mut(opp_id.index()) {
                    b.battle_phase = 3;
                    b.morale = b.morale.saturating_sub(5).max(15);
                }
                push_battle_phase_scene(world, army_id, opp_id, "Rout & Pursuit");
            } else {
                // Final Resolution after Phase 3 (Rout & Pursuit)!
                // Ensure a relieving army is always passed as `atk_id` and the besieger as `def_id`.
                let army_is_besieger = world.sieges.iter().any(|s| s.besieger_army == army_id);
                let (eff_atk, eff_def) = if army_is_besieger {
                    (opp_id, army_id)
                } else {
                    (army_id, opp_id)
                };
                let eff_atk_realm = world
                    .armies
                    .get(eff_atk.index())
                    .map(|a| a.realm_id)
                    .unwrap_or(realm_id);
                let is_allied_relief = world.sieges.iter().any(|s| {
                    s.besieger_army == eff_def && {
                        let war_opt = world.active_wars.iter().find(|w| w.id == war_id);
                        let besieged_realm = war_opt.map(|w| town_war_belligerent(world, w, s.town_id));
                        besieged_realm != Some(eff_atk_realm)
                            || war_opt.is_some_and(|w| {
                                w.allies_atk.contains(&eff_atk_realm)
                                    || w.allies_def.contains(&eff_atk_realm)
                            })
                    }
                });
                if let Some(a) = world.armies.get_mut(army_id.index()) {
                    a.engaged_with = None;
                    a.battle_phase = 0;
                }
                if let Some(b) = world.armies.get_mut(opp_id.index()) {
                    b.engaged_with = None;
                    b.battle_phase = 0;
                }
                resolve_two_phase_battle(world, eff_atk, eff_def, is_allied_relief);
            }
            continue;
        }

        // Smart army AI avoidance (`B-6`): small hosts avoid overwhelmingly stronger (>1.8x) enemy stacks in the open!
        let my_size = world.armies[ai].soldiers.len();
        let near_own_cap = world
            .title(realm_id)
            .and_then(|t| t.capital_town.or(t.town_id))
            .and_then(|cid| world.town(cid))
            .is_some_and(|t| crate::travel::chebyshev_dist(t.center, cur_tile) <= 4);
        if world.armies[ai].retreat_phases == 0 && !near_own_cap && my_size > 0 {
            if let Some(big_foe) = find_nearby_enemy_army(world, army_id, war_id, realm_id, cur_tile, 5) {
                let foe_size = world.armies[big_foe.index()].soldiers.len();
                if foe_size * 10 > my_size * 18 {
                    world.armies[ai].retreat_phases = 8;
                    world.armies[ai].path.clear();
                }
            }
        }

        // Check for new opposing army engagement within 2 tiles -> open Phase 1 (Skirmish)!
        let can_engage =
            world.armies[ai].retreat_phases == 0 && world.armies[ai].battle_cooldown_phases == 0;
        let enemy_army = if can_engage {
            find_nearby_enemy_army(world, army_id, war_id, realm_id, cur_tile, 2)
        } else {
            None
        };
        if let Some(opp_id) = enemy_army {
            initiate_field_battle(world, army_id, opp_id);
            continue;
        }

        if besieging_town.is_some() {
            world.armies[ai].stuck_phases = 0;
            continue;
        }

        // Retreating armies withdraw toward their own capital; otherwise pick strategic target!
        let is_retreating = world.armies[ai].retreat_phases > 0;
        let target_town = if is_retreating {
            world
                .title(realm_id)
                .and_then(|t| t.capital_town.or(t.town_id))
        } else {
            pick_army_target_town(world, army_id, war_id, realm_id)
        };
        world.armies[ai].target_town = target_town;

        let Some(goal_tid) = target_town else {
            world.armies[ai].stuck_phases = 0;
            continue;
        };
        let (raw_goal_center, goal_lm, goal_wall_tier) = match world.town(goal_tid) {
            Some(t) if t.alive => (t.center, t.landmass_id, t.wall_tier),
            _ => continue,
        };
        let (goal_held_by_enemy, goal_is_liberation) = world
            .active_wars
            .iter()
            .find(|w| w.id == war_id)
            .map(|w| is_town_held_by_enemy(world, w, realm_id, goal_tid))
            .unwrap_or((false, false));

        // Check if marching to relieve a friendly besieged town: march directly to the enemy besieger's siege camp!
        let relief_besieger_tile = if !goal_held_by_enemy {
            world
                .sieges
                .iter()
                .find(|s| s.town_id == goal_tid && s.war_id == war_id)
                .and_then(|s| world.armies.get(s.besieger_army.index()))
                .filter(|b| b.active && b.embarked_ship.is_none() && !b.soldiers.is_empty())
                .map(|b| b.tile)
        } else {
            None
        };

        // Walled enemy or enemy-occupied towns MUST be approached right up to the outer wall ring (`B-12`)!
        let goal_center = if let Some(btile) = relief_besieger_tile {
            btile
        } else if goal_held_by_enemy && goal_wall_tier >= 1 {
            crate::siege::find_adjacent_outer_wall_tile(world, goal_tid, cur_tile)
        } else {
            raw_goal_center
        };
        let my_lm = world
            .topology
            .landmass_id
            .get(world.tile_idx(cur_tile.0, cur_tile.1))
            .copied()
            .unwrap_or(0);
        let start_tile = cur_tile;

        // Helper: record `visited_towns` for soldiers passing within 4 tiles of any living town (zero alloc!).
        let record_army_visited = |world: &mut SimWorld, ai_idx: usize, pos: (u16, u16)| {
            let mut near_buf = [TownId(0); 8];
            let mut near_len = 0usize;
            for t in &world.towns {
                if t.alive && crate::travel::chebyshev_dist(t.center, pos) <= 4 && near_len < 8 {
                    near_buf[near_len] = t.id;
                    near_len += 1;
                }
            }
            if near_len == 0 {
                return;
            }
            let s_len = world.armies[ai_idx].soldiers.len();
            for s_i in 0..s_len {
                let pid = world.armies[ai_idx].soldiers[s_i];
                if let Some(p) = world.people.get_mut(pid.index()) {
                    for &tid in &near_buf[..near_len] {
                        if !p.visited_towns.contains(&tid) {
                            p.visited_towns.insert(tid);
                        }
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

            let road_tier = world.tile(cur_tile.0, cur_tile.1).road;
            let on_road = road_tier != RoadTier::None;
            let on_paved = matches!(road_tier, RoadTier::Cobble | RoadTier::PavedHighway);
            let (cav_heavy, has_cav) = {
                let a = &world.armies[ai];
                let n = a.soldiers.len();
                (
                    n > 0 && (a.composition.cavalry as usize) * 5 >= n * 2,
                    a.composition.cavalry > 0,
                )
            };
            let map_bonus: usize = match world.rules.map_size {
                crate::types::WorldSize::Vast => 1,
                crate::types::WorldSize::Colossal => 2,
                crate::types::WorldSize::Titanic => 4,
                _ => 0,
            };
            let cur_terrain = world.tile(cur_tile.0, cur_tile.1).terrain;
            let base_steps: usize = if matches!(
                cur_terrain,
                TerrainKind::Jungle | TerrainKind::DenseDeepwoods | TerrainKind::Marsh
            ) {
                1 // Heavy march through Jungle / DenseDeepwoods / Marsh!
            } else {
                let mut steps = if cav_heavy {
                    if on_paved { 4 } else { 3 }
                } else if has_cav {
                    if on_road { 3 } else { 2 }
                } else if on_paved || (on_road && world.rng.chance_pct(45)) {
                    2
                } else {
                    1
                };
                if has_cav && matches!(cur_terrain, TerrainKind::Savanna | TerrainKind::Steppe) {
                    steps += 1; // Fast cavalry across Savanna & Steppe!
                }
                steps
            };
            let march_steps = if matches!(
                cur_terrain,
                TerrainKind::Jungle | TerrainKind::DenseDeepwoods | TerrainKind::Marsh
            ) {
                1
            } else {
                base_steps + map_bonus
            };
            let arrival_dist: u16 = if goal_held_by_enemy && goal_wall_tier == 0 { 4 } else { 2 };
            for _ in 0..march_steps {
                if crate::travel::chebyshev_dist(cur_tile, goal_center) <= arrival_dist {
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
                        && world.tile(wp.0, wp.1).terrain != TerrainKind::SnowPeak
                    {
                        next_opt = Some(world.armies[ai].path.remove(0));
                    } else {
                        world.armies[ai].path.clear();
                    }
                    break;
                }
                if next_opt.is_none() {
                    next_opt =
                        crate::travel::step_one_land_tile(world, cur_tile, goal_center, true, None)
                            .filter(|&(nx, ny)| world.tile(nx, ny).terrain != TerrainKind::SnowPeak);
                }
                if let Some(next) = next_opt {
                    cur_tile = next;
                    world.armies[ai].tile = cur_tile;
                    let s_len = world.armies[ai].soldiers.len();
                    for s_i in 0..s_len {
                        let pid = world.armies[ai].soldiers[s_i];
                        if let Some(p) = world.people.get_mut(pid.index()) {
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
                        let is_enemy_held = world
                            .active_wars
                            .iter()
                            .find(|w| w.id == war_id)
                            .is_some_and(|w| is_town_held_by_enemy(world, w, realm_id, t.id).0);
                        if is_enemy_held { Some((t.id, t.center)) } else { None }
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

            // Arrived at target staging tile / town!
            if !is_retreating
                && crate::travel::chebyshev_dist(cur_tile, goal_center) <= arrival_dist
            {
                world.armies[ai].stuck_phases = 0;
                if goal_held_by_enemy {
                    let friendly_siege_active = world.sieges.iter().any(|s| {
                        s.town_id == goal_tid
                            && s.war_id == war_id
                            && s.besieger_army != army_id
                    });
                    if goal_wall_tier == 0 {
                        if goal_is_liberation {
                            // Unwalled friendly/allied enemy-occupied town: immediate Liberation Assault!
                            resolve_liberation_assault(world, army_id, goal_tid);
                        } else {
                            // Unwalled enemy settlement: fight local garrison immediately & occupy!
                            resolve_unwalled_garrison_assault(world, army_id, goal_tid);
                        }
                    } else if !friendly_siege_active {
                        // Walled enemy or enemy-occupied friendly town: camp outside outer wall ring & lay siege!
                        crate::siege::start_siege(world, goal_tid, war_id, realm_id, army_id, false);
                    }
                } else {
                    // Friendly unoccupied town -> check if enemy besiegers are here to relieve via paced multi-phase battle!
                    if let Some(besieger) = world
                        .sieges
                        .iter()
                        .find(|s| s.town_id == goal_tid && s.war_id == war_id)
                        .map(|s| s.besieger_army)
                    {
                        let besieger_ready = world.armies.get(besieger.index()).is_some_and(|b| {
                            b.active
                                && !b.soldiers.is_empty()
                                && b.embarked_ship.is_none()
                                && b.engaged_with.is_none()
                        });
                        if besieger_ready && world.armies[ai].battle_cooldown_phases == 0 {
                            initiate_field_battle(world, army_id, besieger);
                        }
                    }
                }
            }
        } else {
            // Overseas target: march via A* to nearest friendly ocean port on our landmass and embark!
            let war_ref = world.active_wars.iter().find(|w| w.id == war_id).cloned();
            let port_town = world
                .towns
                .iter()
                .filter(|t| {
                    t.alive
                        && t.has_ocean_access
                        && t.dock_tier > 0
                        && (my_lm == 0 || t.landmass_id == my_lm)
                        && war_ref.as_ref().map_or_else(
                            || {
                                crate::titles::top_liege(world, t.barony_title) == realm_id
                                    || t.barony_title == realm_id
                            },
                            |w| {
                                let b = town_war_belligerent(world, w, t.id);
                                b == realm_id && !w.occupied_towns.contains(&t.id)
                            },
                        )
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

    // Strictly synchronize field-battle FieldClash VFX with active engaged armies!
    sync_field_battle_scenes(world);
}

#[inline]
fn max_levy_floor(eligible_len: usize, threatened: bool) -> usize {
    eligible_len.saturating_sub(if threatened { 2 } else { 4 })
}

/// Opens a paced 3-phase field battle (`1: Skirmish` -> `2: Main Clash` -> `3: Rout & Pursuit` -> Resolution)
/// between `army_a` and `army_b` with synchronized `VisualSceneKind::FieldClash`.
fn initiate_field_battle(world: &mut SimWorld, army_a: ArmyId, army_b: ArmyId) {
    let Some(a_idx) = world
        .armies
        .get(army_a.index())
        .filter(|a| a.active && !a.soldiers.is_empty() && a.embarked_ship.is_none())
        .map(|_| army_a.index())
    else {
        return;
    };
    let Some(b_idx) = world
        .armies
        .get(army_b.index())
        .filter(|b| b.active && !b.soldiers.is_empty() && b.embarked_ship.is_none())
        .map(|_| army_b.index())
    else {
        return;
    };
    // Ensure armies are physically adjacent (within <= 3 tiles) if engaging a siege camp from town center.
    let (a_tile, b_tile) = (world.armies[a_idx].tile, world.armies[b_idx].tile);
    if crate::travel::chebyshev_dist(a_tile, b_tile) > 3 {
        let meet = crate::travel::step_one_land_tile(world, b_tile, a_tile, true, None).unwrap_or(b_tile);
        let soldiers = world.armies[a_idx].soldiers.clone();
        world.armies[a_idx].prev_tile = a_tile;
        world.armies[a_idx].tile = meet;
        world.armies[a_idx].path.clear();
        for pid in soldiers {
            if let Some(p) = world.person_mut(pid) {
                if p.alive {
                    p.prev_tile = p.tile;
                    p.tile = meet;
                }
            }
        }
    }
    world.armies[a_idx].engaged_with = Some(army_b);
    world.armies[a_idx].battle_phase = 1;
    world.armies[a_idx].stuck_phases = 0;
    world.armies[b_idx].engaged_with = Some(army_a);
    world.armies[b_idx].battle_phase = 1;
    world.armies[b_idx].stuck_phases = 0;

    // Opening Skirmish volley: archer/cavalry chip morale before Main Clash next phase.
    let atk_arch = world.armies[a_idx].composition.archers_marines;
    let def_arch = world.armies[b_idx].composition.archers_marines;
    world.armies[b_idx].morale = world.armies[b_idx]
        .morale
        .saturating_sub(3 + (atk_arch.min(4) as u8))
        .max(25);
    world.armies[a_idx].morale = world.armies[a_idx]
        .morale
        .saturating_sub(3 + (def_arch.min(4) as u8))
        .max(25);
    push_battle_phase_scene(world, army_a, army_b, "Skirmish");
}

fn clear_field_battle_scene_near(world: &mut SimWorld, loc: (u16, u16)) {
    world.active_scenes.retain(|s| {
        if s.kind != VisualSceneKind::FieldClash
            || crate::travel::chebyshev_dist(s.tile, loc) > 4
        {
            return true;
        }
        let is_field_battle = s.label.starts_with("Skirmish:")
            || s.label.starts_with("Main Clash:")
            || s.label.starts_with("Rout & Pursuit:")
            || s.label.contains(" vs ");
        !is_field_battle
    });
}

/// Ensures every field-battle `FieldClash` VFX strictly tracks active engaged armies:
/// removes any lingering field-battle cloud once combat ends (`lingering_battle_anims == 0`).
fn sync_field_battle_scenes(world: &mut SimWorld) {
    let engaged_tiles: Vec<(u16, u16)> = world
        .armies
        .iter()
        .filter(|a| a.active && a.engaged_with.is_some() && !a.soldiers.is_empty())
        .map(|a| a.tile)
        .collect();
    let any_war = !world.active_wars.is_empty();
    let any_siege = !world.sieges.is_empty()
        || world.towns.iter().any(|t| t.alive && t.under_siege.is_some());

    world.active_scenes.retain(|sc| {
        if sc.ttl_subticks == 0 {
            return false;
        }
        match sc.kind {
            VisualSceneKind::FieldClash => {
                let is_field_battle = sc.label.starts_with("Skirmish:")
                    || sc.label.starts_with("Main Clash:")
                    || sc.label.starts_with("Rout & Pursuit:")
                    || sc.label.contains(" vs ");
                if is_field_battle {
                    return any_war
                        && engaged_tiles
                            .iter()
                            .any(|&et| crate::travel::chebyshev_dist(et, sc.tile) <= 4);
                }
                let low = sc.label.to_ascii_lowercase();
                let is_non_war_skirmish =
                    low.contains("raid") || low.contains("bandit") || low.contains("nomad");
                any_war || any_siege || is_non_war_skirmish
            }
            VisualSceneKind::SiegeAssault => any_war || any_siege,
            _ => true,
        }
    });
}

fn push_battle_phase_scene(
    world: &mut SimWorld,
    atk_id: ArmyId,
    def_id: ArmyId,
    phase_label: &str,
) {
    let (Some(a), Some(b)) = (
        world.armies.get(atk_id.index()).cloned(),
        world.armies.get(def_id.index()).cloned(),
    ) else {
        return;
    };
    let loc = b.tile;
    let aname = world
        .title(a.realm_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "Attackers".to_string());
    let bname = world
        .title(b.realm_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "Defenders".to_string());
    let col = world.title(a.realm_id).map(|t| t.color_idx).unwrap_or(1);
    clear_field_battle_scene_near(world, loc);
    clear_field_battle_scene_near(world, a.tile);
    let parts: Vec<PersonId> = a
        .soldiers
        .iter()
        .take(3)
        .chain(b.soldiers.iter().take(3))
        .copied()
        .collect();
    world.push_visual_scene(VisualScene {
        kind: VisualSceneKind::FieldClash,
        tile: loc,
        secondary_tile: Some(a.tile),
        realm_color: col,
        participants: parts,
        ttl_subticks: 8,
        label: format!("{}: {} vs {}", phase_label, aname, bname),
    });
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
    let army_start = world.first_active_army.min(world.armies.len());
    world
        .armies[army_start..]
        .iter()
        .find(|other| {
            other.active
                && other.id != my_id
                && other.war_id == war_id
                && other.embarked_ship.is_none()
                && other.retreat_phases == 0
                && other.battle_cooldown_phases == 0
                && other.engaged_with.is_none()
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

    let my_tile = world.armies.get(army_id.index()).map(|a| a.tile).unwrap_or((4, 4));
    let my_lm = world
        .topology
        .landmass_id
        .get(world.tile_idx(my_tile.0, my_tile.1))
        .copied()
        .unwrap_or(0);
    let is_ally = war.allies_atk.contains(&realm_id) || war.allies_def.contains(&realm_id);
    let war_leader = if war.is_attacker_side(realm_id) {
        war.attackers.first().copied()
    } else {
        war.defenders.first().copied()
    };
    let leader_cap = war_leader
        .and_then(|lr| world.title(lr))
        .and_then(|t| t.capital_town.or(t.town_id));

    // Priority 1: Relieve a besieged friendly or allied town (prioritizing same landmass & war leader's capital!)
    let besieged_ally_town = world
        .sieges
        .iter()
        .filter(|s| s.war_id == war_id && war.is_opposing(realm_id, s.attacker_realm))
        .filter_map(|s| {
            let t = world.town(s.town_id)?;
            if !t.alive {
                return None;
            }
            let same_lm_pen = if my_lm == 0 || t.landmass_id == my_lm { 0u32 } else { 400 };
            let cap_bonus = if Some(t.id) == leader_cap { 0u32 } else { 30 };
            let dist = crate::travel::chebyshev_dist(t.center, my_tile) as u32;
            Some((same_lm_pen + cap_bonus + dist, t.id))
        })
        .min_by_key(|&(score, tid)| (score, tid))
        .map(|(_, tid)| tid);
    if let Some(rel_tid) = besieged_ally_town {
        return Some(rel_tid);
    }

    // Priority 1b: Intercept an enemy field army closing in (<= 10 tiles) on an unoccupied friendly/allied town!
    let army_start = world.first_active_army.min(world.armies.len());
    let threatened_home = world.armies[army_start..].iter().find_map(|enemy| {
        if !enemy.active
            || enemy.war_id != war_id
            || enemy.embarked_ship.is_some()
            || enemy.soldiers.is_empty()
            || !war.is_opposing(realm_id, enemy.realm_id)
        {
            return None;
        }
        world.towns.iter().find_map(|t| {
            if !t.alive || war.occupied_towns.contains(&t.id) {
                return None;
            }
            let owner_b = town_war_belligerent(world, war, t.id);
            let is_friendly =
                !war.is_opposing(realm_id, owner_b) && (war.involves(owner_b) || owner_b == realm_id);
            if is_friendly && crate::travel::chebyshev_dist(t.center, enemy.tile) <= 10 {
                Some(t.id)
            } else {
                None
            }
        })
    });
    if let Some(threat_tid) = threatened_home {
        return Some(threat_tid);
    }

    // Priority 1c: Liberate a friendly or allied town currently occupied by an opposing realm!
    let own_cap = world
        .title(realm_id)
        .and_then(|t| t.capital_town.or(t.town_id));
    let liberation_target = world
        .towns
        .iter()
        .filter(|t| t.alive && is_town_held_by_enemy(world, war, realm_id, t.id).1)
        .min_by_key(|t| {
            let same_lm_pen = if my_lm == 0 || t.landmass_id == my_lm { 0u32 } else { 450 };
            let cap_pen = if Some(t.id) == own_cap {
                0u32
            } else if Some(t.id) == leader_cap {
                10
            } else {
                30
            };
            (
                same_lm_pen + cap_pen + crate::travel::chebyshev_dist(t.center, my_tile) as u32,
                t.id,
            )
        })
        .map(|t| t.id);
    if let Some(lib_tid) = liberation_target {
        return Some(lib_tid);
    }

    // Priority 2 (`P-4` Allied Army Coordination): Allied realms rally to the war leader's active target
    // or reinforce a threatened friendly siege instead of wandering to separate fronts!
    if is_ally {
        // 2a. Screen/reinforce an active friendly siege if an enemy host is approaching (<= 14 tiles)
        let threatened_siege = world.sieges.iter().find_map(|s| {
            if s.war_id != war_id || war.is_opposing(realm_id, s.attacker_realm) {
                return None;
            }
            let st = world.town(s.town_id)?;
            let foe_near = world.armies[army_start..].iter().any(|e| {
                e.active
                    && e.war_id == war_id
                    && e.embarked_ship.is_none()
                    && !e.soldiers.is_empty()
                    && war.is_opposing(realm_id, e.realm_id)
                    && crate::travel::chebyshev_dist(st.center, e.tile) <= 14
            });
            if foe_near { Some(s.town_id) } else { None }
        });
        if let Some(st_id) = threatened_siege {
            return Some(st_id);
        }

        // 2b. Rally onto the war leader's current offensive target_town!
        if let Some(lr) = war_leader {
            let leader_target = world.armies[army_start..].iter().find_map(|la| {
                if !la.active || la.war_id != war_id || la.realm_id != lr {
                    return None;
                }
                let tgt = la.target_town?;
                let (held, _) = is_town_held_by_enemy(world, war, realm_id, tgt);
                let already_besieged_safely = world
                    .sieges
                    .iter()
                    .any(|s| s.town_id == tgt && s.war_id == war_id);
                if held && !already_besieged_safely {
                    Some(tgt)
                } else {
                    None
                }
            });
            if let Some(lt) = leader_target {
                return Some(lt);
            }
        }
    }

    // Priority 3: Unoccupied enemy war goal town (unless another friendly army already safely besieges it
    // while secondary enemy towns remain open to capture under multi-town war score!).
    let already_besieged_by_ally = |tid: TownId| -> bool {
        world.sieges.iter().any(|s| {
            s.town_id == tid
                && s.war_id == war_id
                && !war.is_opposing(realm_id, s.attacker_realm)
                && s.besieger_army != army_id
        })
    };
    if let Some(gt) = war.target_town {
        if is_town_held_by_enemy(world, war, realm_id, gt).0 && !already_besieged_by_ally(gt) {
            return Some(gt);
        }
    }

    // Priority 4: Systematically besiege remaining unoccupied secondary enemy towns (preferring
    // unbesieged same-landmass towns so attackers conquer multi-town realms cleanly instead of stalling!).
    world
        .towns
        .iter()
        .filter(|t| t.alive && is_town_held_by_enemy(world, war, realm_id, t.id).0)
        .min_by_key(|t| {
            let same_lm_penalty = if my_lm == 0 || t.landmass_id == my_lm { 0u32 } else { 500 };
            let besieged_penalty = if already_besieged_by_ally(t.id) { 180u32 } else { 0u32 };
            let wall_penalty = (t.wall_tier as u32) * 8;
            (
                same_lm_penalty
                    + besieged_penalty
                    + wall_penalty
                    + crate::travel::chebyshev_dist(t.center, my_tile) as u32,
                t.id,
            )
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

    // Reinforcing Multi-Army Coalition Battles: pull allied active armies within 2 tiles into
    // combined battle power & casualty pool!
    let war_snap = world.active_wars.iter().find(|w| w.id == war_id).cloned();
    let army_start = world.first_active_army.min(world.armies.len());
    let mut atk_coalition: Vec<ArmyId> = vec![atk_army_id];
    let mut def_coalition: Vec<ArmyId> = vec![def_army_id];
    if let Some(ref w) = war_snap {
        for other in &world.armies[army_start..] {
            if !other.active
                || other.war_id != war_id
                || other.id == atk_army_id
                || other.id == def_army_id
                || other.embarked_ship.is_some()
                || other.retreat_phases > 0
                || other.soldiers.is_empty()
                || crate::travel::chebyshev_dist(other.tile, loc) > 2
            {
                continue;
            }
            if !w.is_opposing(atk_army.realm_id, other.realm_id) {
                atk_coalition.push(other.id);
            } else if !w.is_opposing(def_army.realm_id, other.realm_id) {
                def_coalition.push(other.id);
            }
        }
    }

    // Track allied armies participating in real combat!
    let war_allies_involved = atk_coalition.len() > 1
        || def_coalition.len() > 1
        || war_snap.as_ref().is_some_and(|w| {
            w.allies_atk.contains(&atk_army.realm_id)
                || w.allies_def.contains(&atk_army.realm_id)
                || w.allies_atk.contains(&def_army.realm_id)
                || w.allies_def.contains(&def_army.realm_id)
        });
    if war_allies_involved {
        world.counters.allied_armies_fought =
            world.counters.allied_armies_fought.saturating_add(1);
    }

    // Single authoritative combined power computation (+ defender ambush bonus in Jungle/DenseDeepwoods/Marsh)!
    let mut atk_base_power: u32 = 0;
    let mut atk_start_n: usize = 0;
    let mut atk_max_gear = atk_army.gear_tier;
    for &aid in &atk_coalition {
        if let Some(a) = world.armies.get(aid.index()) {
            atk_base_power = atk_base_power.saturating_add(compute_army_power(world, a, terrain, 0));
            atk_start_n += a.soldiers.len();
            if a.gear_tier > atk_max_gear {
                atk_max_gear = a.gear_tier;
            }
        }
    }
    let mut def_base_power: u32 = 0;
    let mut def_start_n: usize = 0;
    let mut def_max_gear = def_army.gear_tier;
    for &did in &def_coalition {
        if let Some(d) = world.armies.get(did.index()) {
            def_base_power =
                def_base_power.saturating_add(compute_army_power(world, d, terrain, wall_tier));
            def_start_n += d.soldiers.len();
            if d.gear_tier > def_max_gear {
                def_max_gear = d.gear_tier;
            }
        }
    }
    // Defender ambush bonus (+15%) in Jungle / DenseDeepwoods / Marsh!
    if matches!(
        terrain,
        TerrainKind::Jungle | TerrainKind::DenseDeepwoods | TerrainKind::Marsh
    ) {
        def_base_power = (def_base_power.saturating_mul(115)) / 100;
    }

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

    // --- PHASE 1 & 2: CLASH CASUALTIES (proportional lethality across coalition armies; applied via atomic `on_person_died` FIRST!) ---
    let mut atk_losses: u16 = 0;
    let mut def_losses: u16 = 0;

    let win_start_n = if attacker_won { atk_start_n } else { def_start_n };
    let lose_start_n = if attacker_won { def_start_n } else { atk_start_n };
    let (win_coalition, lose_coalition) = if attacker_won {
        (&atk_coalition, &def_coalition)
    } else {
        (&def_coalition, &atk_coalition)
    };
    let (win_eff, lose_eff) = if attacker_won {
        (atk_eff, def_eff)
    } else {
        (def_eff, atk_eff)
    };
    let ratio_x100 = ((win_eff as u64).saturating_mul(100) / (lose_eff.max(1) as u64))
        .clamp(100, 300) as usize;
    let (win_clash_pct, lose_clash_pct) = if ratio_x100 < 125 {
        (18usize, 28usize)
    } else if ratio_x100 < 165 {
        (14usize, 34usize)
    } else {
        (10usize, 40usize)
    };
    let win_floor = if win_start_n >= 4 { 1 } else { 0 };
    let win_kill_target = ((win_start_n * win_clash_pct + 50) / 100)
        .max(win_floor)
        .min(win_start_n.saturating_sub(1))
        .min(18);
    let lose_floor = if lose_start_n >= 5 { 2 } else { 1 };
    let lose_kill_target = ((lose_start_n * lose_clash_pct + 50) / 100)
        .max(lose_floor)
        .min(lose_start_n)
        .min(28);

    // Distribute casualties proportionally across all coalition armies on each side!
    let mut win_slain = 0usize;
    let mut win_rem_kills = win_kill_target;
    for (idx, &waid) in win_coalition.iter().enumerate() {
        if win_rem_kills == 0 {
            break;
        }
        let sz = world.armies.get(waid.index()).map(|a| a.soldiers.len()).unwrap_or(0);
        let share = if idx + 1 == win_coalition.len() {
            win_rem_kills
        } else {
            ((win_kill_target * sz) / win_start_n.max(1)).min(win_rem_kills)
        };
        let s = apply_army_casualties(world, waid, share);
        win_slain += s;
        win_rem_kills = win_rem_kills.saturating_sub(s);
    }

    let mut lose_slain_p1 = 0usize;
    let mut lose_rem_kills = lose_kill_target;
    for (idx, &laid) in lose_coalition.iter().enumerate() {
        if lose_rem_kills == 0 {
            break;
        }
        let sz = world.armies.get(laid.index()).map(|a| a.soldiers.len()).unwrap_or(0);
        let share = if idx + 1 == lose_coalition.len() {
            lose_rem_kills
        } else {
            ((lose_kill_target * sz) / lose_start_n.max(1)).min(lose_rem_kills)
        };
        let s = apply_army_casualties(world, laid, share);
        lose_slain_p1 += s;
        lose_rem_kills = lose_rem_kills.saturating_sub(s);
    }

    // --- PHASE 3: ROUT & PURSUIT (levies raise white flag if >= 50% lost in main clash!) ---
    let broke_early_white_flag = lose_slain_p1 * 2 >= lose_start_n;
    let pursuit_strength = (win_comp.cavalry as usize * 3 + win_comp.archers_marines as usize).min(20);
    let remaining_losers = world
        .armies
        .get(lose_id.index())
        .map(|a| a.soldiers.len())
        .unwrap_or(0);
    let pursuit_kills = if !broke_early_white_flag && remaining_losers >= 3 {
        let pursuit_pct = 10 + pursuit_strength;
        ((remaining_losers * pursuit_pct + 50) / 100)
            .max(1)
            .min(remaining_losers.saturating_sub(1))
            .min(12)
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
    let mut captured_primary_ruler: Option<PersonId> = None;
    let mut captured_minor_rulers: Vec<(PersonId, TownId, u32)> = Vec::new();
    let capture_cap = (surviving_losers.len() / 4).min(3);
    let win_cmd = world
        .armies
        .get(win_id.index())
        .and_then(|a| a.commander)
        .or_else(|| world.title(win_realm).and_then(|t| t.holder));

    let opposing_primary_ruler = war_snap.as_ref().and_then(|w| {
        let primary_enemy = if w.is_attacker_side(win_realm) {
            w.defenders.first().copied()
        } else {
            w.attackers.first().copied()
        };
        primary_enemy.and_then(|r| world.title(r)).and_then(|t| t.holder)
    });

    for pid in surviving_losers.into_iter().take(capture_cap) {
        if !world.rng.chance_pct(45) {
            continue;
        }
        // Double-check alive right before imprisoning (`slain_and_captured_same_person == 0`)!
        let (is_alive, is_ruler, is_noble, home_t) = match world.person(pid) {
            Some(p) if p.alive => (
                true,
                crate::titles::is_sitting_ruler(world, pid),
                matches!(p.role, SocialRole::LandedNoble { .. }),
                p.home_town,
            ),
            _ => continue,
        };
        if !is_alive {
            continue;
        }
        let captor_town_faith = world.town(captor_town).and_then(|t| t.faith_id);
        let captor_ruler_faith = world
            .title(win_realm)
            .and_then(|t| t.holder)
            .and_then(|h| world.person(h))
            .and_then(|p| p.faith_id);
        if world.faiths.iter().any(|f| {
            f.head_of_faith == Some(pid)
                && (captor_town_faith == Some(f.id) || captor_ruler_faith == Some(f.id))
        }) {
            continue;
        }
        let ransom = if is_ruler {
            captured_ruler_or_heir = true;
            if Some(pid) == opposing_primary_ruler {
                captured_primary_ruler = Some(pid);
            } else {
                captured_minor_rulers.push((pid, home_t, 220));
            }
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
                    let vname = world.full_name(victor);
                    let tname = world
                        .town(captor_town)
                        .map(|t| t.name.clone())
                        .unwrap_or_else(|| "the field".to_string());
                    let yr = world.clock.year;
                    if let Some(art) = world.artifacts.get_mut(aid.index()) {
                        art.provenance.push(crate::types::ProvenanceHop {
                            year: yr,
                            holder_name: vname,
                            town_name: tname,
                            reason: "Spoil of battle".to_string(),
                        });
                        if art.provenance.len() > 5 {
                            let excess = art.provenance.len() - 5;
                            art.provenance.drain(..excess);
                        }
                    }
                }
            }
        }
    }

    // Track allied siege relief if winning allied army broke an enemy besieger!
    if is_allied_relief && attacker_won {
        crate::siege::lift_sieges_for_army(world, lose_id);
        world.counters.allied_siege_reliefs =
            world.counters.allied_siege_reliefs.saturating_add(1);
    }

    // Immediate negotiated ransom for captured non-primary rulers when solvent!
    for (rpid, rhome, r_amt) in captured_minor_rulers {
        let paid = if world.person(rpid).is_some_and(|p| p.wealth >= r_amt) {
            crate::economy::transfer_person_town_gold(world, rpid, captor_town, r_amt, true)
        } else if world.town(rhome).is_some_and(|t| t.treasury >= r_amt) {
            crate::economy::transfer_town_gold(world, rhome, captor_town, r_amt)
        } else {
            0
        };
        if paid > 0 {
            world.economy_ledger.total_ransoms_paid = world
                .economy_ledger
                .total_ransoms_paid
                .saturating_add(paid as u64);
            world.counters.ransoms_paid = world.counters.ransoms_paid.saturating_add(1);
            let htile = crate::travel::safe_town_tile(world, rhome);
            if let Some(p) = world.person_mut(rpid) {
                p.tile = htile;
                p.activity = ActivityMode::InTown {
                    task: TownTask::Idle,
                };
            }
        }
    }

    // Combat reverse-engineering & battlefield tech exposure!
    if let (Some(w_cap), Some(l_cap)) = (
        world
            .title(win_realm)
            .and_then(|t| t.capital_town.or(t.town_id)),
        world
            .title(lose_realm)
            .and_then(|t| t.capital_town.or(t.town_id)),
    ) {
        crate::tech::grant_battlefield_tech_exposure(world, w_cap, l_cap);
    }
    if atk_max_gear != def_max_gear {
        let lower_realm = if atk_max_gear < def_max_gear {
            atk_army.realm_id
        } else {
            def_army.realm_id
        };
        if let Some(cap) = world
            .title(lower_realm)
            .and_then(|t| t.capital_town.or(t.town_id))
        {
            if let Some(t) = world.town_mut(cap) {
                let next_mil_tech = [
                    TechId::Metallurgy,
                    TechId::SteelArms,
                    TechId::Blackpowder,
                    TechId::PikeAndShot,
                    TechId::FieldArtillery,
                ]
                .into_iter()
                .find(|tech| !t.known_techs.contains(tech));
                if let Some(tech) = next_mil_tech {
                    let entry = t.tech_progress.entry(tech).or_insert(0);
                    *entry = entry.saturating_add(20).min(100);
                }
            }
        }
    }

    // Recompute exact compositions for all participating winning armies & set battle cooldown!
    for &waid in win_coalition {
        if let Some(ws) = world.armies.get(waid.index()).map(|a| a.soldiers.clone()) {
            let wcomp = compute_army_composition(world, &ws);
            if let Some(wa) = world.armies.get_mut(waid.index()) {
                wa.composition = wcomp;
                wa.battle_cooldown_phases = 8; // 2 full days before next clash (prevents multi-battle spam!)
            }
        }
    }

    // Rout defeated army (shatter if < 2 soldiers left -> set Title.rally_cooldown_days!; otherwise retreat 3 tiles!).
    for &laid in lose_coalition {
        let l_realm = world.armies.get(laid.index()).map(|a| a.realm_id).unwrap_or(lose_realm);
        let loser_rem = world
            .armies
            .get(laid.index())
            .map(|a| a.soldiers.len())
            .unwrap_or(0);
        if loser_rem < 2 {
            crate::siege::lift_sieges_for_army(world, laid);
            disband_army(world, laid);
            apply_shattered_rally_cooldown(world, l_realm);
        } else {
            crate::siege::lift_sieges_for_army(world, laid);
            let lose_cap = world
                .title(l_realm)
                .and_then(|t| t.capital_town.or(t.town_id));
            let retreat_goal = lose_cap
                .and_then(|tid| world.town(tid).map(|t| t.center))
                .unwrap_or(loc);
            let mut rtile = world
                .armies
                .get(laid.index())
                .map(|a| a.tile)
                .unwrap_or(loc);
            for _ in 0..3 {
                if let Some(next) =
                    crate::travel::step_one_land_tile(world, rtile, retreat_goal, true, None)
                {
                    rtile = next;
                } else {
                    break;
                }
            }
            let lsoldiers = world
                .armies
                .get(laid.index())
                .map(|a| a.soldiers.clone())
                .unwrap_or_default();
            let lcomp = compute_army_composition(world, &lsoldiers);
            if let Some(la) = world.armies.get_mut(laid.index()) {
                la.morale = la.morale.saturating_sub(35).max(15);
                la.target_town = lose_cap;
                la.target_tile = retreat_goal;
                la.path.clear();
                la.prev_tile = la.tile;
                la.tile = rtile;
                la.retreat_phases = 16; // 4 full days of disengagement retreat
                la.battle_cooldown_phases = 16;
                la.composition = lcomp;
            }
            for pid in lsoldiers {
                if let Some(p) = world.person_mut(pid) {
                    if p.alive && matches!(p.activity, ActivityMode::InArmy { .. }) {
                        p.prev_tile = p.tile;
                        p.tile = rtile;
                    }
                }
            }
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
    let mut war_origin_cid = None;
    if let Some(war) = world.active_wars.iter_mut().find(|w| w.id == war_id) {
        war_origin_cid = war.origin_chronicle_id;
        let atk_side_won = (war.is_attacker_side(atk_army.realm_id) && attacker_won)
            || (war.is_defender_side(atk_army.realm_id) && !attacker_won);
        let sign: i16 = if atk_side_won { 1 } else { -1 };
        let battle_delta: i16 = if (atk_losses + def_losses) >= 6 { 18 } else { 12 };
        war.battle_score = (war.battle_score + sign * battle_delta).clamp(-35, 35);
        if captured_primary_ruler.is_some() {
            // Immediate negotiated surrender on primary opposing ruler capture!
            war.prisoner_score = sign * 50;
            decisive_outcome = Some(if atk_side_won {
                WarOutcome::AttackerVictory
            } else {
                WarOutcome::DefenderVictory
            });
        } else if captured_ruler_or_heir {
            war.prisoner_score = (war.prisoner_score + sign * 35).clamp(-45, 45);
        } else if prisoners_taken > 0 {
            war.prisoner_score = (war.prisoner_score + sign * 6).clamp(-45, 45);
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

        if decisive_outcome.is_none() {
            if let Some(&primary_atk) = war.attackers.first() {
                let s = war.score_for(primary_atk);
                if s >= 100 {
                    decisive_outcome = Some(WarOutcome::AttackerVictory);
                } else if s <= -100 {
                    decisive_outcome = Some(WarOutcome::DefenderVictory);
                }
            }
        }
    }
    if let Some((tid, _)) = nearby_town {
        if let Some(t) = world.town_mut(tid) {
            t.last_battle = Some(record.clone());
        }
    }

    // Record Regional Struggle catalyst & HistoricSite battlefield for major clashes!
    let battle_region = world.tile(loc.0, loc.1).region_id;
    crate::struggles::record_catalyst(
        world,
        battle_region,
        crate::types::StruggleCatalyst::BorderSkirmish,
        (atk_losses + def_losses).max(4),
    );
    if (atk_losses + def_losses) >= 6 && world.historic_sites.len() < 40 {
        let hs_id = world.historic_sites.len() as u32;
        let place = nearby_town
            .and_then(|(tid, _)| world.town(tid).map(|t| t.name.clone()))
            .unwrap_or_else(|| format!("the Field of {}", atk_name));
        world.historic_sites.push(crate::types::HistoricSite {
            id: hs_id,
            name: format!("Battle of {}", place),
            tile: loc,
            year: world.clock.year,
            casualties: (atk_losses + def_losses) as u32,
            description: record.summary_line.clone(),
        });
    }

    // Battle is now concluded — immediately clear the active FieldClash cloud so it NEVER lingers!
    clear_field_battle_scene_near(world, loc);
    clear_field_battle_scene_near(world, atk_army.tile);
    let _ = broke_early_white_flag;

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
        war_origin_cid,
    );

    if let Some(outcome) = decisive_outcome {
        end_war(world, war_id, outcome);
    }
}

fn apply_army_casualties(world: &mut SimWorld, army_id: ArmyId, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    let commander = world.armies.get(army_id.index()).and_then(|a| a.commander);
    let mut rank_and_file: Vec<PersonId> = world
        .armies
        .get(army_id.index())
        .map(|a| {
            a.soldiers
                .iter()
                .copied()
                .filter(|&pid| {
                    Some(pid) != world.inhabited_person
                        && Some(pid) != commander
                        && world.person(pid).is_some_and(|p| p.alive)
                })
                .collect()
        })
        .unwrap_or_default();

    // Deterministically distribute casualties across ranks (Fisher-Yates using world.rng)
    // so losses never always hit `soldiers[0..count]`!
    for i in (1..rank_and_file.len()).rev() {
        let j = world.rng.gen_range_usize(i + 1);
        rank_and_file.swap(i, j);
    }
    if let Some(cmd) = commander {
        let cmd_in_army = world
            .armies
            .get(army_id.index())
            .is_some_and(|a| a.soldiers.contains(&cmd));
        if Some(cmd) != world.inhabited_person
            && cmd_in_army
            && world.person(cmd).is_some_and(|p| p.alive)
        {
            rank_and_file.push(cmd);
        }
    }
    let victims: Vec<PersonId> = rank_and_file.into_iter().take(count).collect();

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
        a.horses_mounted = a.horses_mounted.min(a.soldiers.len().min(u16::MAX as usize) as u16);
    }
    slain
}

/// Recomputes an army's exact 3-pillar composition strictly from its living soldier roster
/// and backed mounts (`Army.horses_mounted` when soldiers belong to an army). Never invents
/// unbacked cavalry for knights or commanders without real horses!
pub fn compute_army_composition(world: &SimWorld, soldiers: &[PersonId]) -> ArmyComposition {
    let living: Vec<PersonId> = soldiers
        .iter()
        .copied()
        .filter(|&pid| world.person(pid).is_some_and(|p| p.alive))
        .collect();
    if living.is_empty() {
        return ArmyComposition::default();
    }

    // Check if these soldiers belong to a raised Army so we enforce its exact `horses_mounted` budget.
    let army_mount_budget: Option<u16> = living.iter().find_map(|&pid| {
        if let Some(p) = world.person(pid) {
            if let ActivityMode::InArmy { army_id } = p.activity {
                return world.armies.get(army_id.index()).map(|a| a.horses_mounted);
            }
        }
        None
    });

    let mut comp = ArmyComposition::default();
    if let Some(budget) = army_mount_budget {
        // Strictly back cavalry by `army.horses_mounted` (capped at living count), never inflating!
        let max_cav = (budget as usize).min(living.len());
        let mut mounted_flags = vec![false; living.len()];
        // Order candidate indices by (is_knight DESC, combat skill DESC, index ASC) for skill-driven cavalry!
        let mut order: Vec<usize> = (0..living.len()).collect();
        order.sort_by_key(|&i| {
            let (is_k, combat) = world
                .person(living[i])
                .map(|p| (p.is_knight, p.skills.combat))
                .unwrap_or((false, 0));
            (std::cmp::Reverse(is_k), std::cmp::Reverse(combat), i)
        });
        for &i in order.iter().take(max_cav) {
            mounted_flags[i] = true;
        }

        for (idx, &pid) in living.iter().enumerate() {
            if mounted_flags[idx] {
                comp.cavalry += 1;
                continue;
            }
            let (role, gov) = world
                .person(pid)
                .map(|p| {
                    let g = world
                        .town(p.home_town)
                        .and_then(|t| world.title(crate::titles::top_liege(world, t.barony_title)))
                        .map(|ti| ti.government)
                        .unwrap_or(GovernmentForm::FeudalMonarchy);
                    (p.role, g)
                })
                .unwrap_or((
                    SocialRole::Commoner {
                        work: crate::types::CommonerWork::Laborer,
                    },
                    GovernmentForm::FeudalMonarchy,
                ));
            if is_skirmisher_role(role, gov) {
                comp.archers_marines += 1;
            } else {
                comp.infantry += 1;
            }
        }
    } else {
        // Standalone roster evaluation: cap cavalry strictly by actual town horse stockpiles (zero free knight mounts!).
        let mut avail_by_town: BTreeMap<TownId, u32> = BTreeMap::new();
        let mut order: Vec<usize> = (0..living.len()).collect();
        order.sort_by_key(|&i| {
            let (is_k, combat) = world
                .person(living[i])
                .map(|p| (p.is_knight, p.skills.combat))
                .unwrap_or((false, 0));
            (std::cmp::Reverse(is_k), std::cmp::Reverse(combat), i)
        });
        for &idx in &order {
            let pid = living[idx];
            let Some(p) = world.person(pid) else {
                continue;
            };
            let home_tid = p.home_town;
            let stock = avail_by_town.entry(home_tid).or_insert_with(|| {
                world
                    .town(home_tid)
                    .map(|t| t.stockpiles[GoodKind::Horses as usize])
                    .unwrap_or(0)
            });
            let want_mount = p.is_knight || p.skills.combat >= 40;
            if want_mount && *stock > 0 {
                *stock -= 1;
                comp.cavalry += 1;
            } else {
                let gov = world
                    .town(home_tid)
                    .and_then(|t| world.title(crate::titles::top_liege(world, t.barony_title)))
                    .map(|ti| ti.government)
                    .unwrap_or(GovernmentForm::FeudalMonarchy);
                if is_skirmisher_role(p.role, gov) {
                    comp.archers_marines += 1;
                } else {
                    comp.infantry += 1;
                }
            }
        }
    }
    comp
}

/// Recalculates realistic multi-town occupation war score (weighted by capital=2, secondary=1,
/// capped at ±55 while unoccupied enemy towns remain so occupying ONLY a multi-town enemy's
/// capital NEVER pushes war score to 100%!). Total 100% occupation of ALL enemy living towns
/// immediately reaches ±100% decisive victory.
fn recompute_war_occupation_scores(world: &mut SimWorld, war_idx: usize) -> Option<WarOutcome> {
    let (war_snapshot, occ_set) = {
        let w = &world.active_wars[war_idx];
        (w.clone(), w.occupied_towns.clone())
    };

    let def_cap = war_snapshot
        .defenders
        .first()
        .and_then(|&r| world.title(r))
        .and_then(|t| t.capital_town.or(t.town_id));
    let atk_cap = war_snapshot
        .attackers
        .first()
        .and_then(|&r| world.title(r))
        .and_then(|t| t.capital_town.or(t.town_id));

    let mut total_def = 0i32;
    let mut occ_def = 0i32;
    let mut total_def_weight = 0i32;
    let mut occ_def_weight = 0i32;

    let mut total_atk = 0i32;
    let mut occ_atk = 0i32;
    let mut total_atk_weight = 0i32;
    let mut occ_atk_weight = 0i32;

    for t in &world.towns {
        if !t.alive {
            continue;
        }
        let owner_b = town_war_belligerent(world, &war_snapshot, t.id);
        if war_snapshot.defenders.contains(&owner_b) {
            let w = if Some(t.id) == def_cap { 2 } else { 1 };
            total_def += 1;
            total_def_weight += w;
            if occ_set.contains(&t.id) {
                occ_def += 1;
                occ_def_weight += w;
            }
        } else if war_snapshot.attackers.contains(&owner_b) {
            let w = if Some(t.id) == atk_cap { 2 } else { 1 };
            total_atk += 1;
            total_atk_weight += w;
            if occ_set.contains(&t.id) {
                occ_atk += 1;
                occ_atk_weight += w;
            }
        }
    }

    let war = &mut world.active_wars[war_idx];
    let def_pct = if total_def_weight > 0 {
        (occ_def_weight * 55) / total_def_weight
    } else {
        0
    };
    let atk_pct = if total_atk_weight > 0 {
        (occ_atk_weight * 55) / total_atk_weight
    } else {
        0
    };
    war.occupation_score = (def_pct - atk_pct).clamp(-55, 55) as i16;

    // Total occupation of ALL enemy living towns immediately reaches ±100% decisive victory!
    if total_def > 0 && occ_def >= total_def {
        war.occupation_score = 60;
        war.war_goal_score = 40;
        if war.battle_score < 0 {
            war.battle_score = 0;
        }
        return Some(WarOutcome::AttackerVictory);
    }
    if total_atk > 0 && occ_atk >= total_atk {
        war.occupation_score = -60;
        war.war_goal_score = -40;
        if war.battle_score > 0 {
            war.battle_score = 0;
        }
        return Some(WarOutcome::DefenderVictory);
    }

    if let Some(&primary_atk) = war.attackers.first() {
        let sc = war.score_for(primary_atk);
        if sc >= 100 {
            return Some(WarOutcome::AttackerVictory);
        } else if sc <= -100 {
            return Some(WarOutcome::DefenderVictory);
        }
    }
    None
}

/// Applies proportional occupation war score: occupying 100% of an opposing side's living towns
/// (including 1/1 for a single-settlement realm!) immediately forces ±100% decisive victory,
/// while occupying ONLY a multi-town enemy's capital grants weighted occupation + war goal (< 100%).
/// If `occupier_realm` is on the SAME side as `occupied_town`'s owner, automatically delegates
/// to `apply_liberation_war_score` so liberated towns are restored cleanly!
pub fn apply_occupation_war_score(
    world: &mut SimWorld,
    war_id: WarId,
    occupied_town: TownId,
    occupier_realm: TitleId,
) -> Option<WarOutcome> {
    let war_idx = world.active_wars.iter().position(|w| w.id == war_id)?;
    let (same_side, target_town, atk_side_occ) = {
        let w = &world.active_wars[war_idx];
        let owner_b = town_war_belligerent(world, w, occupied_town);
        let same = !w.is_opposing(occupier_realm, owner_b)
            && (owner_b == occupier_realm || w.involves(owner_b));
        (same, w.target_town, w.is_attacker_side(occupier_realm))
    };
    if same_side {
        return apply_liberation_war_score(world, war_id, occupied_town, occupier_realm);
    }

    {
        let war = &mut world.active_wars[war_idx];
        war.occupied_towns.insert(occupied_town);
        war.occupied_by.insert(occupied_town, occupier_realm);
        if target_town == Some(occupied_town) {
            let sign: i16 = if atk_side_occ { 1 } else { -1 };
            war.war_goal_score = (war.war_goal_score + sign * 15).clamp(-25, 25);
        }
    }

    recompute_war_occupation_scores(world, war_idx)
}

/// Removes enemy occupation from a liberated friendly/allied town and recalculates war scores!
pub fn apply_liberation_war_score(
    world: &mut SimWorld,
    war_id: WarId,
    liberated_town: TownId,
    liberator_realm: TitleId,
) -> Option<WarOutcome> {
    let war_idx = world.active_wars.iter().position(|w| w.id == war_id)?;
    {
        let war = &mut world.active_wars[war_idx];
        let was_occupied = war.occupied_towns.remove(&liberated_town);
        war.occupied_by.remove(&liberated_town);
        if was_occupied && war.target_town == Some(liberated_town) {
            // Reclaim war-goal control cleanly!
            let sign: i16 = if war.is_attacker_side(liberator_realm) { 1 } else { -1 };
            war.war_goal_score = (war.war_goal_score + sign * 15).clamp(-25, 25);
        }
    }
    recompute_war_occupation_scores(world, war_idx)
}

/// Immediate Liberation Assault against an enemy-occupied unwalled friendly/allied settlement!
/// Fights the enemy occupation garrison without harming friendly townsfolk, restores control on
/// victory, and updates war score cleanly.
pub fn resolve_liberation_assault(
    world: &mut SimWorld,
    army_id: ArmyId,
    town_id: TownId,
) {
    let Some(army) = world.armies.get(army_id.index()).cloned() else {
        return;
    };
    if !army.active || army.soldiers.is_empty() {
        return;
    }
    let Some((town_name, center, garrison, def_gear)) = world.town(town_id).map(|t| {
        (
            t.name.clone(),
            t.center,
            t.garrison_strength.max(3),
            t.gear_tier,
        )
    }) else {
        return;
    };
    let occupier_realm = world
        .active_wars
        .iter()
        .find(|w| w.id == army.war_id)
        .and_then(|w| w.occupied_by.get(&town_id).copied());

    let terrain = world.tile(center.0, center.1).terrain;
    let atk_power = compute_army_power(world, &army, terrain, 0);
    // Enemy occupation detachment in an unwalled friendly town is a small holding force
    // surrounded by sympathetic citizens, outnumbered by a relieving field host.
    let occ_detachment = (garrison / 3).clamp(1, 3);
    let def_power = ((occ_detachment as f32 * 14.0 * def_gear.multiplier()) * 10.0)
        .round()
        .max(10.0) as u32;
    let atk_roll = world.rng.gen_inclusive_i32(-10, 10);
    let def_roll = world.rng.gen_inclusive_i32(-10, 10);
    let atk_eff = ((atk_power as i64) * (100 + atk_roll as i64) / 100).max(1) as u32;
    let def_eff = ((def_power as i64) * (100 + def_roll as i64) / 100).max(1) as u32;
    let attacker_won = atk_eff >= def_eff;

    let atk_loss_target = if attacker_won {
        if garrison >= 6 && army.soldiers.len() >= 5 { 1 } else { 0 }
    } else {
        (army.soldiers.len() / 4).clamp(1, 3)
    };
    let atk_losses = apply_army_casualties(world, army_id, atk_loss_target) as u16;
    let def_losses = if attacker_won {
        (garrison / 2).clamp(1, 4)
    } else {
        (garrison / 4).clamp(1, 2)
    };

    let atk_name = world
        .title(army.realm_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "Liberators".to_string());
    let occ_name = occupier_realm
        .and_then(|r| world.title(r))
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "Occupying Garrison".to_string());

    let rec = BattleRecord {
        year: world.clock.year,
        season: world.clock.season,
        location: center,
        town_id: Some(town_id),
        attacker_name: atk_name.clone(),
        defender_name: occ_name.clone(),
        attacker_count: army.soldiers.len() as u16,
        defender_count: garrison,
        attacker_inf: army.composition.infantry,
        attacker_cav: army.composition.cavalry,
        attacker_arch: army.composition.archers_marines,
        defender_inf: garrison,
        defender_cav: 0,
        defender_arch: 0,
        attacker_power_x10: atk_power,
        defender_power_x10: def_power,
        attacker_gear: army.gear_tier,
        defender_gear: def_gear,
        attacker_cmd_bonus_pct: commander_bonus_pct(world, army.commander, army.realm_id) as i16,
        defender_cmd_bonus_pct: 0,
        wall_bonus_pct: 0,
        terrain_bonus_pct: 0,
        attacker_roll_pct: atk_roll as i16,
        defender_roll_pct: def_roll as i16,
        attacker_casualties: atk_losses,
        defender_casualties: def_losses,
        prisoners_taken: 0,
        attacker_won,
        summary_line: format!(
            "Liberation Assault: {} {} {} from {} (garrison {}) — losses {}-{}.",
            atk_name,
            if attacker_won { "liberated" } else { "failed to liberate" },
            town_name,
            occ_name,
            garrison,
            atk_losses,
            def_losses
        ),
    };

    if let Some(t) = world.town_mut(town_id) {
        t.last_battle = Some(rec.clone());
        if attacker_won {
            t.garrison_strength = t.garrison_strength.max(4);
        }
    }
    if let Some(w) = world.active_wars.iter_mut().find(|w| w.id == army.war_id) {
        w.battles.push(rec.clone());
    }
    world.counters.three_pillar_battles = world.counters.three_pillar_battles.saturating_add(1);

    if attacker_won {
        if let Some(a) = world.armies.get_mut(army_id.index()) {
            a.battle_cooldown_phases = 6;
            a.target_town = None;
        }
        let war_origin = world
            .active_wars
            .iter()
            .find(|w| w.id == army.war_id)
            .and_then(|w| w.origin_chronicle_id);
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::War,
            true,
            format!("{} liberated {} from {}", atk_name, town_name, occ_name),
            rec.summary_line,
            Some(town_id),
            Some(center),
            Vec::new(),
            war_origin,
        );
        if let Some(outcome) =
            apply_liberation_war_score(world, army.war_id, town_id, army.realm_id)
        {
            end_war(world, army.war_id, outcome);
        }
    } else if let Some(a) = world.armies.get_mut(army_id.index()) {
        a.retreat_phases = 12;
        a.battle_cooldown_phases = 12;
        a.morale = a.morale.saturating_sub(25).max(15);
    }
    sync_town_garrison_strength(world, town_id);
}

/// Immediate local Garrison Battle & occupation for unwalled settlements (`wall_tier == 0`).
pub fn resolve_unwalled_garrison_assault(
    world: &mut SimWorld,
    army_id: ArmyId,
    town_id: TownId,
) {
    let Some(army) = world.armies.get(army_id.index()).cloned() else {
        return;
    };
    if !army.active || army.soldiers.is_empty() {
        return;
    }
    let Some((town_name, center, garrison, def_gear, def_barony, loot_gold)) =
        world.town(town_id).map(|t| {
            (
                t.name.clone(),
                t.center,
                t.garrison_strength.max(2),
                t.gear_tier,
                t.barony_title,
                (t.treasury / 5).min(60),
            )
        })
    else {
        return;
    };

    let terrain = world.tile(center.0, center.1).terrain;
    let atk_power = compute_army_power(world, &army, terrain, 0);
    // Unwalled local town watch is noticeably weaker than a field army (18 base vs 30+ field soldier)
    let def_power = ((garrison as f32 * 18.0 * def_gear.multiplier()) * 10.0).round().max(10.0) as u32;
    let atk_roll = world.rng.gen_inclusive_i32(-10, 10);
    let def_roll = world.rng.gen_inclusive_i32(-10, 10);
    let atk_eff = ((atk_power as i64) * (100 + atk_roll as i64) / 100).max(1) as u32;
    let def_eff = ((def_power as i64) * (100 + def_roll as i64) / 100).max(1) as u32;
    let attacker_won = atk_eff >= def_eff;

    let atk_loss_target = if attacker_won {
        if garrison >= 6 && army.soldiers.len() >= 5 { 1 } else { 0 }
    } else {
        (army.soldiers.len() / 4).clamp(1, 3)
    };
    let atk_losses = apply_army_casualties(world, army_id, atk_loss_target) as u16;
    let mut def_losses: u16 = 0;
    if attacker_won {
        let def_kill_cap = (garrison as usize / 3).clamp(1, 3);
        for _ in 0..def_kill_cap {
            let victim = world.town(town_id).and_then(|t| {
                if t.residents.len() <= 10 {
                    return None;
                }
                t.residents.iter().copied().find(|&pid| {
                    Some(pid) != world.inhabited_person
                        && !crate::titles::is_sitting_ruler(world, pid)
                        && world.person(pid).is_some_and(|p| p.alive && p.age >= 16)
                })
            });
            if let Some(v) = victim {
                crate::people::on_person_died(world, v, DeathCause::Battle);
                def_losses += 1;
            } else {
                break;
            }
        }
        if def_losses == 0 {
            def_losses = 1;
        }
    }

    let atk_name = world
        .title(army.realm_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "Attackers".to_string());
    let def_top = crate::titles::top_liege(world, def_barony);
    let def_name = if def_top == army.realm_id {
        world
            .title(def_barony)
            .map(|t| t.name.clone())
            .filter(|n| n != &atk_name)
            .unwrap_or_else(|| format!("Garrison of {}", town_name))
    } else {
        world
            .title(def_top)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| town_name.clone())
    };

    let rec = BattleRecord {
        year: world.clock.year,
        season: world.clock.season,
        location: center,
        town_id: Some(town_id),
        attacker_name: atk_name.clone(),
        defender_name: def_name.clone(),
        attacker_count: army.soldiers.len() as u16,
        defender_count: garrison,
        attacker_inf: army.composition.infantry,
        attacker_cav: army.composition.cavalry,
        attacker_arch: army.composition.archers_marines,
        defender_inf: garrison,
        defender_cav: 0,
        defender_arch: 0,
        attacker_power_x10: atk_power,
        defender_power_x10: def_power,
        attacker_gear: army.gear_tier,
        defender_gear: def_gear,
        attacker_cmd_bonus_pct: commander_bonus_pct(world, army.commander, army.realm_id) as i16,
        defender_cmd_bonus_pct: 0,
        wall_bonus_pct: 0,
        terrain_bonus_pct: 0,
        attacker_roll_pct: atk_roll as i16,
        defender_roll_pct: def_roll as i16,
        attacker_casualties: atk_losses,
        defender_casualties: def_losses,
        prisoners_taken: 0,
        attacker_won,
        summary_line: format!(
            "{} {} unwalled {} (garrison {}) — losses {}-{}.",
            atk_name,
            if attacker_won { "occupied" } else { "was repelled from" },
            town_name,
            garrison,
            atk_losses,
            def_losses
        ),
    };

    if let Some(t) = world.town_mut(town_id) {
        t.last_battle = Some(rec.clone());
        if attacker_won {
            t.garrison_strength = (t.garrison_strength / 3).max(2);
            t.war_scar_seasons = t.war_scar_seasons.max(4);
        }
    }
    if let Some(w) = world.active_wars.iter_mut().find(|w| w.id == army.war_id) {
        w.battles.push(rec.clone());
    }
    world.counters.three_pillar_battles = world.counters.three_pillar_battles.saturating_add(1);

    let win_col = world.title(army.realm_id).map(|t| t.color_idx).unwrap_or(1);
    world.push_visual_scene(VisualScene {
        kind: VisualSceneKind::FieldClash,
        tile: center,
        secondary_tile: None,
        realm_color: win_col,
        participants: Vec::new(),
        ttl_subticks: 5,
        label: format!("Garrison clash at {}", town_name),
    });

    if attacker_won {
        if let Some(cap) = world.title(army.realm_id).and_then(|t| t.capital_town.or(t.town_id)) {
            if cap != town_id && loot_gold > 0 {
                let _ = crate::economy::transfer_town_gold(world, town_id, cap, loot_gold);
            }
        }
        if let Some(a) = world.armies.get_mut(army_id.index()) {
            a.battle_cooldown_phases = 6;
            a.target_town = None;
        }
        let war_origin = world
            .active_wars
            .iter()
            .find(|w| w.id == army.war_id)
            .and_then(|w| w.origin_chronicle_id);
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::War,
            true,
            format!("{} swept aside the garrison and occupied {}", atk_name, town_name),
            rec.summary_line,
            Some(town_id),
            Some(center),
            Vec::new(),
            war_origin,
        );
        if let Some(outcome) =
            apply_occupation_war_score(world, army.war_id, town_id, army.realm_id)
        {
            end_war(world, army.war_id, outcome);
        }
    } else {
        let rem = world
            .armies
            .get(army_id.index())
            .map(|a| a.soldiers.len())
            .unwrap_or(0);
        if rem < 2 {
            disband_army(world, army_id);
            apply_shattered_rally_cooldown(world, army.realm_id);
        } else if let Some(a) = world.armies.get_mut(army_id.index()) {
            a.retreat_phases = 12;
            a.battle_cooldown_phases = 12;
            a.morale = a.morale.saturating_sub(25).max(15);
        }
    }
    sync_town_garrison_strength(world, town_id);
}

/// Disbands `army_id` cleanly, returning surviving soldiers home (`InTown { Idle }`)
/// and returning at most `army.horses_mounted` (never minting free horses!).
pub fn disband_army(world: &mut SimWorld, army_id: ArmyId) {
    let (army_realm, army_tile, surviving_horses, return_towns) =
        match world.armies.get(army_id.index()) {
            Some(a) if a.active => {
                let mut towns: Vec<TownId> = a
                    .source_towns
                    .iter()
                    .copied()
                    .filter(|&tid| world.town(tid).is_some_and(|t| t.alive))
                    .collect();
                if towns.is_empty() {
                    if let Some(cap) =
                        world.title(a.realm_id).and_then(|t| t.capital_town.or(t.town_id))
                    {
                        if world.town(cap).is_some_and(|t| t.alive) {
                            towns.push(cap);
                        }
                    }
                }
                let backed = (a.horses_mounted as u32)
                    .min(a.composition.cavalry as u32)
                    .min(a.soldiers.len() as u32);
                (a.realm_id, Some(a.tile), backed, towns)
            }
            _ => return,
        };
    // Enforce rally cooldown whenever a realm's field army is disbanded or shattered
    // (8 days = 1 season; halved to 4 days with `StandingRegiments`).
    apply_shattered_rally_cooldown(world, army_realm);
    if surviving_horses > 0 && !return_towns.is_empty() {
        for h_i in 0..surviving_horses {
            let rt = return_towns[(h_i as usize) % return_towns.len()];
            if let Some(t) = world.town_mut(rt) {
                t.stockpiles[GoodKind::Horses as usize] =
                    t.stockpiles[GoodKind::Horses as usize].saturating_add(1);
            }
        }
    }
    let engaged_opp = world.armies.get(army_id.index()).and_then(|a| a.engaged_with);
    if let Some(oid) = engaged_opp {
        if let Some(o) = world.armies.get_mut(oid.index()) {
            if o.engaged_with == Some(army_id) {
                o.engaged_with = None;
                o.battle_phase = 0;
            }
        }
    }
    let soldiers = match world.armies.get_mut(army_id.index()) {
        Some(a) => {
            a.active = false;
            a.embarked_ship = None;
            a.camped_tonight = false;
            a.engaged_with = None;
            a.battle_phase = 0;
            a.horses_mounted = 0;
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
    let ship_start = world.first_active_ship.min(world.ships.len());
    for ship in &mut world.ships[ship_start..] {
        if ship.active && ship.carrying_army == Some(army_id) {
            ship.carrying_army = None;
        }
    }
    let mut started_walk_home = false;
    type ReturnPathCache = BTreeMap<((u16, u16), TownId), Option<Vec<(u16, u16)>>>;
    let mut cached_ret_paths: ReturnPathCache =
        BTreeMap::new();
    for pid in soldiers {
        let Some((alive, home_town, cur_tile, exiled_from, activity)) = world
            .person(pid)
            .map(|p| (p.alive, p.home_town, p.tile, p.exiled_from, p.activity.clone()))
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

        let home_open = world
            .town(home_town)
            .is_some_and(|t| t.alive && t.under_siege.is_none())
            && exiled_from != Some(home_town);
        let dist = crate::travel::chebyshev_dist(cur_tile, home_center);
        let on_land = crate::topology::is_passable_on_foot(world, cur_tile.0, cur_tile.1);
        let same_landmass = on_land && {
            let cur_lm = world
                .topology
                .landmass_id
                .get(world.tile_idx(cur_tile.0, cur_tile.1))
                .copied()
                .unwrap_or(0);
            let home_lm = world.town(home_town).map(|t| t.landmass_id).unwrap_or(0);
            cur_lm != 0 && home_lm != 0 && cur_lm == home_lm
        };

        if home_open && same_landmass && (3..=45).contains(&dist) {
            let ret_path_opt = cached_ret_paths
                .entry((cur_tile, home_town))
                .or_insert_with(|| crate::topology::find_land_route(world, cur_tile, home_center))
                .clone();
            if let Some(ret_path) = ret_path_opt {
                if !ret_path.is_empty() {
                    if let Some(p) = world.person_mut(pid) {
                        p.prev_tile = cur_tile;
                        p.carrying = crate::types::CarryKind::None;
                        p.activity = ActivityMode::InFieldMission {
                            mission: crate::types::FieldMission {
                                kind: crate::types::FieldMissionKind::DiplomaticEnvoy,
                                origin_town: home_town,
                                target_tile: home_center,
                                rations_days: dist.saturating_add(12).max(24),
                                camped_tonight: false,
                                sponsor_id: None,
                                returning_home: true,
                                path: ret_path,
                                discovered_towns: Vec::new(),
        pending_proposal: None,
        target_realm: None,
                            },
                        };
                    }
                    crate::travel::register_field_traveler(world, pid);
                    started_walk_home = true;
                    continue;
                }
            }
        }

        if let Some(p) = world.person_mut(pid) {
            p.prev_tile = p.tile;
            p.tile = home_center;
            p.carrying = crate::types::CarryKind::None;
            p.activity = ActivityMode::InTown {
                task: TownTask::Idle,
            };
        }
    }
    for rt in return_towns {
        sync_town_garrison_strength(world, rt);
    }
    let _ = started_walk_home;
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

    // 2. Disband all armies belonging to this war & purge any combat scenes for this war!
    let war_armies: Vec<ArmyId> = world
        .armies
        .iter()
        .filter(|a| a.active && a.war_id == war_id)
        .map(|a| a.id)
        .collect();
    for aid in war_armies {
        disband_army(world, aid);
    }
    sync_field_battle_scenes(world);

    let primary_atk = war.attackers.first().copied();
    let primary_def = war.defenders.first().copied();

    // 3. Apply Peace Terms cleanly by WarOutcome & WarType!
    match (outcome, primary_atk, primary_def) {
        (WarOutcome::AttackerVictory, Some(atk), Some(def)) => {
            match war.war_type {
                WarType::Independence | WarType::ColonialIndependence => {
                    for &atk_title in &war.attackers {
                        let sub_towns = crate::titles::subordinate_towns(world, atk_title);
                        for tid in &sub_towns {
                            world
                                .town_locks
                                .town_fealty_lock_until
                                .retain(|&(lt, _), _| lt != *tid);
                            world.town_locks.crushed_rebellion_until.remove(tid);
                            if let Some(town) = world.town_mut(*tid) {
                                town.colonial_autonomy_desire = 0;
                                town.colonial_charter_vassal = false;
                                town.colony_stage = ColonyStage::Metropole;
                            }
                        }
                        let _ = crate::titles::set_liege_checked(world, atk_title, None, true);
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
                            let _ = crate::economy::transfer_town_gold(world, dc, ac, loot);
                        }
                    }
                }
                _ => {
                    // Territorial transfer or full vassal-chain subjugation on capital conquest!
                    let prize_town = war
                        .target_town
                        .or_else(|| war.occupied_towns.iter().next().copied());
                    if let Some(pt) = prize_town {
                        let def_cap = crate::titles::realm_capital_town(world, def);
                        let def_tier = world
                            .title(def)
                            .map(|t| t.tier)
                            .unwrap_or(TitleTier::Barony);
                        let def_in_other_war = world.active_wars.iter().any(|w| w.involves(def));
                        let took_def_capital = def_cap == Some(pt);

                        let mut atk_realm =
                            if world.title(atk).map(|t| t.tier) == Some(TitleTier::Barony) {
                                crate::titles::promote_realm_to_tier(world, atk, TitleTier::Duchy)
                                    .unwrap_or(atk)
                            } else {
                                atk
                            };
                        if took_def_capital
                            && def_tier == TitleTier::Duchy
                            && world.title(atk_realm).map(|t| t.tier) == Some(TitleTier::Duchy)
                        {
                            atk_realm =
                                crate::titles::promote_realm_to_tier(world, atk_realm, TitleTier::Kingdom)
                                    .unwrap_or(atk_realm);
                        }
                        let atk_tier = world
                            .title(atk_realm)
                            .map(|t| t.tier)
                            .unwrap_or(TitleTier::Barony);

                        // If victor outranks the defeated Duchy/Kingdom and seized its capital,
                        // subjugate the entire defeated crown + its intact vassal chain!
                        let subjugated = took_def_capital
                            && !def_in_other_war
                            && def_tier >= TitleTier::Duchy
                            && atk_tier > def_tier
                            && def != atk_realm
                            && world.title(def).is_some_and(|t| t.dissolved_year.is_none());

                        if subjugated && crate::titles::set_liege(world, def, Some(atk_realm)).is_ok() {
                            let year = world.clock.year;
                            if let Some(dt) = world.title_mut(def) {
                                dt.fealty_sworn_year = Some(year);
                            }
                            let sub_towns = crate::titles::subordinate_towns(world, def);
                            for st in sub_towns {
                                world
                                    .town_locks
                                    .town_fealty_lock_until
                                    .retain(|&(lt, _), _| lt != st);
                                world.town_locks.crushed_rebellion_until.remove(&st);
                                world.town_locks.stamp_fealty_lock(
                                    st,
                                    atk_realm,
                                    year,
                                    crate::types::TOWN_FEALTY_LOCK_YEARS,
                                );
                            }
                            world.pacts.retain(|p| p.realm_a != def && p.realm_b != def);
                            crate::diplomacy::sync_shared_realm_maps(world, atk_realm);
                        } else {
                            // Multi-Province Peace Treaty (`E-4`): decisive victories (>=85% -> up to 3, >=65% -> up to 2)
                            // annex contiguous occupied defender border baronies alongside `prize_town`!
                            let final_score = war.score_for(atk);
                            let max_annex: usize = if final_score >= 85
                                && matches!(
                                    war.war_type,
                                    WarType::Conquest
                                        | WarType::DeJureReunification
                                        | WarType::HolyWar
                                        | WarType::Coalition
                                ) {
                                3
                            } else if final_score >= 65 {
                                2
                            } else {
                                1
                            };
                            let atk_cap_pos = crate::titles::realm_capital_town(world, atk_realm)
                                .and_then(|cid| world.town(cid))
                                .map(|t| t.center)
                                .unwrap_or((0, 0));
                            // Enforce Contiguous Peace Annexations (`disconnected_peace_annexation == 0`):
                            // Build the attacker's current owned town set and only annex contiguous
                            // neighbor towns (via `town_edges`, sea-port reach, or same-landmass adjacency).
                            let mut frontier: BTreeSet<TownId> = world
                                .towns
                                .iter()
                                .filter(|t| {
                                    t.alive
                                        && (t.barony_title == atk_realm
                                            || crate::titles::top_liege(world, t.barony_title)
                                                == atk_realm)
                                })
                                .map(|t| t.id)
                                .collect();
                            let is_contiguous = |world: &SimWorld,
                                                 cand: TownId,
                                                 owned: &BTreeSet<TownId>|
                             -> bool {
                                if owned.is_empty() {
                                    return true;
                                }
                                let cand_coastal = world
                                    .town(cand)
                                    .is_some_and(|t| t.has_ocean_access && t.dock_tier > 0);
                                let owned_has_port = owned.iter().any(|&o| {
                                    world
                                        .town(o)
                                        .is_some_and(|t| t.has_ocean_access && t.dock_tier > 0)
                                });
                                if cand_coastal && owned_has_port {
                                    return true;
                                }
                                if !world.town_edges.is_empty() {
                                    return world.town_edges.iter().any(|e| {
                                        (e.a == cand && owned.contains(&e.b))
                                            || (e.b == cand && owned.contains(&e.a))
                                    });
                                }
                                let Some(ct) = world.town(cand) else {
                                    return false;
                                };
                                owned.iter().any(|&o| {
                                    world.town(o).is_some_and(|ot| {
                                        ot.landmass_id == ct.landmass_id
                                            && crate::travel::chebyshev_dist(ot.center, ct.center)
                                                <= 40
                                    })
                                })
                            };

                            let mut to_annex: Vec<TownId> = Vec::new();
                            if is_contiguous(world, pt, &frontier) {
                                to_annex.push(pt);
                                frontier.insert(pt);
                            }
                            if to_annex.len() < max_annex {
                                let mut extras: Vec<(u32, TownId)> = war
                                    .occupied_towns
                                    .iter()
                                    .copied()
                                    .filter(|&ot| {
                                        !to_annex.contains(&ot)
                                            && world.town(ot).is_some_and(|t| {
                                                let owner_b = town_war_belligerent(world, &war, ot);
                                                t.alive
                                                    && owner_b != atk_realm
                                                    && war.is_defender_side(owner_b)
                                            })
                                    })
                                    .map(|ot| {
                                        let pos = world.town(ot).map(|t| t.center).unwrap_or((0, 0));
                                        let d = crate::travel::chebyshev_dist(atk_cap_pos, pos) as u32;
                                        (d, ot)
                                    })
                                    .collect();
                                extras.sort_by_key(|&(d, ot)| (d, ot));
                                for (_, ot) in extras {
                                    if to_annex.len() >= max_annex {
                                        break;
                                    }
                                    if is_contiguous(world, ot, &frontier) {
                                        to_annex.push(ot);
                                        frontier.insert(ot);
                                    }
                                }
                            }
                            // Fallback: if no occupied town was contiguous, keep war goal only if single-town war.
                            if to_annex.is_empty() && is_contiguous(world, pt, &frontier) {
                                to_annex.push(pt);
                            }
                            let atk_holder = world.title(atk_realm).and_then(|t| t.holder);
                            for annex_tid in to_annex {
                                world
                                    .town_locks
                                    .town_fealty_lock_until
                                    .retain(|&(lt, _), _| lt != annex_tid);
                                world.town_locks.crushed_rebellion_until.remove(&annex_tid);
                                if let Some(barony) = world.town(annex_tid).map(|t| t.barony_title) {
                                    if atk_tier > TitleTier::Barony {
                                        let _ = crate::titles::set_liege(world, barony, Some(atk_realm));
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
                    // Decisive external victory (>= 70 score): impose conserved upfront + 10-year war reparations (`E-4`)!
                    if is_external_war_type(war.war_type) && war.score_for(atk) >= 70 {
                        if let (Some(ac), Some(dc)) = (
                            world.title(atk).and_then(|t| t.capital_town.or(t.town_id)),
                            world.title(def).and_then(|t| t.capital_town.or(t.town_id)),
                        ) {
                            if ac != dc && world.town(ac).is_some_and(|t| t.alive) && world.town(dc).is_some_and(|t| t.alive) {
                                let upfront = world.town(dc).map(|t| (t.treasury / 4).min(60)).unwrap_or(0);
                                if upfront > 0 {
                                    let _ = crate::economy::transfer_town_gold(world, dc, ac, upfront);
                                }
                                let (dc_pop, dc_debt) = world
                                    .town(dc)
                                    .map(|t| (t.residents.len() as u32, t.debt_total))
                                    .unwrap_or((0, 999));
                                if dc_debt < 180 && dc_pop >= 8 {
                                    let indemnity = (dc_pop * 2).clamp(30, 110);
                                    let lid = crate::id::LoanId(world.loans.len() as u32);
                                    world.loans.push(crate::types::DebtLoan {
                                        id: lid,
                                        borrower_town: dc,
                                        creditor_town: Some(ac),
                                        creditor_guild: None,
                                        creditor_person: None,
                                        principal: indemnity,
                                        amount_due: indemnity,
                                        due_year: world.clock.year.saturating_add(10),
                                        defaulted: false,
                                    });
                                    if let Some(dt) = world.town_mut(dc) {
                                        dt.debt_total = dt.debt_total.saturating_add(indemnity);
                                    }
                                }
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
                    // Ensure crushed rebel actually remains a vassal of the victorious crown;
                    // never stamp a vassal-rebellion lockdown onto an independent title!
                    if world
                        .title(reb_title)
                        .is_some_and(|t| t.de_facto_liege.is_none())
                    {
                        let _ = crate::titles::set_liege(world, reb_title, Some(def));
                    }
                    let is_vassal = world
                        .title(reb_title)
                        .is_some_and(|t| t.de_facto_liege.is_some());
                    if let Some(rt) = world.title_mut(reb_title) {
                        if is_vassal {
                            rt.crushed_rebellion_until_year = Some(lock_until);
                        }
                        rt.tenure_years_under_liege = 0;
                    }
                    for tid in crate::titles::subordinate_towns(world, reb_title) {
                        if is_vassal {
                            world.town_locks.stamp_crushed_rebellion(
                                tid,
                                world.clock.year,
                                TOWN_TRUCE_YEARS,
                            );
                        }
                        if let Some(town) = world.town_mut(tid) {
                            town.colonial_autonomy_desire =
                                town.colonial_autonomy_desire.saturating_sub(40);
                            town.in_revolt = false;
                            // Revolt crushed: wipe clandestine org, seize rebel war chest (0g drift!),
                            // and raise pacification dread to deter immediate repeat uprisings.
                            town.rebel_organization = 0;
                            let seized_chest = town.rebel_war_chest;
                            town.rebel_war_chest = 0;
                            town.treasury = town.treasury.saturating_add(seized_chest);
                            town.pacification_dread =
                                town.pacification_dread.saturating_add(45).min(100);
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
                                let yr = world.clock.year;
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
                                    crate::narrative_db::push_notable_memory(
                                        p.memory_bank.get_or_insert_with(Default::default),
                                        crate::types::TimedMemory {
                                            year: yr,
                                            group: crate::types::MemoryGroup::Personal,
                                            weight: 85,
                                            tag: "revolt_crushed".to_string(),
                                            text: "Rebellion crushed and cast into the crown dungeon."
                                                .to_string(),
                                        },
                                    );
                                }
                                scrub_person_from_factions(world, reb_leader);
                            } else if let Some(p) = world.person_mut(reb_leader) {
                                p.traitor_revocation_cause = true;
                            }
                        }
                    }
                }
            } else {
                // External defender victory: conserved upfront + 10-year war reparations indemnity (`E-4`)!
                if let (Some(ac), Some(dc)) = (
                    world.title(atk).and_then(|t| t.capital_town.or(t.town_id)),
                    world.title(def).and_then(|t| t.capital_town.or(t.town_id)),
                ) {
                    if ac != dc {
                        let rep = world.town(ac).map(|t| (t.treasury / 4).min(60)).unwrap_or(0);
                        if rep > 0 {
                            let _ = crate::economy::transfer_town_gold(world, ac, dc, rep);
                        }
                        let (ac_pop, ac_debt) = world
                            .town(ac)
                            .map(|t| (t.residents.len() as u32, t.debt_total))
                            .unwrap_or((0, 999));
                        if war.score_for(def) >= 70 && ac_debt < 180 && ac_pop >= 8 {
                            let indemnity = (ac_pop * 2).clamp(30, 110);
                            let lid = crate::id::LoanId(world.loans.len() as u32);
                            world.loans.push(crate::types::DebtLoan {
                                id: lid,
                                borrower_town: ac,
                                creditor_town: Some(dc),
                                creditor_guild: None,
                                creditor_person: None,
                                principal: indemnity,
                                amount_due: indemnity,
                                due_year: world.clock.year.saturating_add(10),
                                defaulted: false,
                            });
                            if let Some(at) = world.town_mut(ac) {
                                at.debt_total = at.debt_total.saturating_add(indemnity);
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }

    // 3b. Allied Battle Participation Spoils (conserved gold transfer from loser capital to victorious allies!)
    match (outcome, primary_atk, primary_def) {
        (WarOutcome::AttackerVictory, Some(_), Some(def)) if !war.allies_atk.is_empty() => {
            if let Some(dc) = world.title(def).and_then(|t| t.capital_town.or(t.town_id)) {
                let per_ally = world
                    .town(dc)
                    .map(|t| (t.treasury / 6).min(30))
                    .unwrap_or(0)
                    / (war.allies_atk.len() as u32).max(1);
                if per_ally > 0 {
                    for &ally in &war.allies_atk {
                        if let Some(ac) =
                            world.title(ally).and_then(|t| t.capital_town.or(t.town_id))
                        {
                            let _ = crate::economy::transfer_town_gold(world, dc, ac, per_ally);
                        }
                    }
                }
            }
        }
        (WarOutcome::DefenderVictory, Some(atk), Some(_)) if !war.allies_def.is_empty() => {
            if let Some(ac) = world.title(atk).and_then(|t| t.capital_town.or(t.town_id)) {
                let per_ally = world
                    .town(ac)
                    .map(|t| (t.treasury / 6).min(30))
                    .unwrap_or(0)
                    / (war.allies_def.len() as u32).max(1);
                if per_ally > 0 {
                    for &ally in &war.allies_def {
                        if let Some(dc) =
                            world.title(ally).and_then(|t| t.capital_town.or(t.town_id))
                        {
                            let _ = crate::economy::transfer_town_gold(world, ac, dc, per_ally);
                        }
                    }
                }
            }
        }
        _ => {}
    }

    // 3c. Major Crown Defeat weakens pacification dread by ~55% across the defeated realm's towns!
    let defeated_primary = match (outcome, primary_atk, primary_def) {
        (WarOutcome::AttackerVictory, _, Some(def)) => Some(def),
        (WarOutcome::DefenderVictory, Some(atk), _) => Some(atk),
        _ => None,
    };
    if let Some(defeated_realm) = defeated_primary {
        let def_towns = crate::titles::realm_towns(world, defeated_realm);
        for tid in def_towns {
            if let Some(t) = world.town_mut(tid) {
                t.pacification_dread = ((t.pacification_dread as u16 * 45) / 100) as u8;
            }
        }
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
            world.town_locks.clear_embargo(a, b);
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
    let war_origin = war.origin_chronicle_id;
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
        war_origin,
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
        sync_town_garrison_strength(world, tid);
    }

    // 1b. Conserved Seasonal Field Pay (~1g/soldier/season from realm capital to soldiers' purses;
    //     broke crown suffers morale collapse & deserters returning home!).
    let army_start = world.first_active_army.min(world.armies.len());
    let active_army_ids: Vec<(ArmyId, TitleId)> = world.armies[army_start..]
        .iter()
        .filter(|a| a.active && !a.soldiers.is_empty())
        .map(|a| (a.id, a.realm_id))
        .collect();
    for (aid, realm_id) in active_army_ids {
        let cap_opt = world
            .title(realm_id)
            .and_then(|t| t.capital_town.or(t.town_id));
        let soldiers = world
            .armies
            .get(aid.index())
            .map(|a| a.soldiers.clone())
            .unwrap_or_default();
        let mut unpaid = 0usize;
        for &pid in &soldiers {
            let paid = cap_opt
                .map(|cap| crate::economy::transfer_person_town_gold(world, pid, cap, 1, false))
                .unwrap_or(0);
            if paid == 0 {
                unpaid += 1;
            }
        }
        if unpaid * 2 >= soldiers.len().max(1) {
            // Broke crown: morale loss + 1..=2 deserters slip home (if army > 3)!
            let mut deserted: Vec<PersonId> = Vec::new();
            let commander = world.armies.get(aid.index()).and_then(|a| a.commander);
            if let Some(a) = world.armies.get_mut(aid.index()) {
                a.morale = a.morale.saturating_sub(15).max(10);
                let deserter_cap = if a.soldiers.len() > 6 {
                    2
                } else if a.soldiers.len() > 3 {
                    1
                } else {
                    0
                };
                for &pid in a.soldiers.iter().rev() {
                    if deserted.len() >= deserter_cap {
                        break;
                    }
                    if Some(pid) != commander && Some(pid) != world.inhabited_person {
                        deserted.push(pid);
                    }
                }
                if !deserted.is_empty() {
                    a.soldiers.retain(|id| !deserted.contains(id));
                    a.horses_mounted =
                        a.horses_mounted.min(a.soldiers.len().min(u16::MAX as usize) as u16);
                }
            }
            for pid in deserted {
                if let Some(ht) = world.person(pid).map(|p| p.home_town) {
                    let safe = crate::travel::safe_town_tile(world, ht);
                    if let Some(p) = world.person_mut(pid) {
                        if p.alive {
                            p.tile = safe;
                            p.activity = ActivityMode::InTown {
                                task: TownTask::Idle,
                            };
                        }
                    }
                    sync_town_garrison_strength(world, ht);
                }
            }
            if let Some(rem) = world.armies.get(aid.index()).map(|a| a.soldiers.clone()) {
                let comp = compute_army_composition(world, &rem);
                if let Some(a) = world.armies.get_mut(aid.index()) {
                    a.composition = comp;
                }
            }
        }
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

        let atk_has_towns = world.towns.iter().any(|t| {
            if !t.alive {
                return false;
            }
            let war = &world.active_wars[wi];
            let b = town_war_belligerent(world, war, t.id);
            war.is_attacker_side(b)
        });
        let def_has_towns = world.towns.iter().any(|t| {
            if !t.alive {
                return false;
            }
            let war = &world.active_wars[wi];
            let b = town_war_belligerent(world, war, t.id);
            war.is_defender_side(b)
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

        // Compute real economic war exhaustion drivers (harvest levies in Autumn, scorched tiles, debt/insolvency)
        let is_harvest = world.clock.season == Season::Autumn;
        let mut atk_econ_we: u8 = 2;
        let mut def_econ_we: u8 = 2;
        for t in &world.towns {
            if !t.alive {
                continue;
            }
            let b = town_war_belligerent(world, &world.active_wars[wi], t.id);
            let econ_pen: u8 = (if t.war_scar_seasons > 0 { 2 } else { 0 })
                + (if t.debt_total > 0 || t.treasury < 15 { 2 } else { 0 })
                + (if is_harvest { 1 } else { 0 });
            if world.active_wars[wi].is_attacker_side(b) {
                atk_econ_we = atk_econ_we.saturating_add(econ_pen).min(10);
            } else if world.active_wars[wi].is_defender_side(b) {
                def_econ_we = def_econ_we.saturating_add(econ_pen).min(10);
            }
        }

        let war = &mut world.active_wars[wi];
        war.blockade_score = ((def_blockaded - atk_blockaded) * 8).clamp(-20, 20);

        // War score moves ONLY from real visible battles, occupations, and naval blockades!
        // Only tick positive war_goal_score when the war goal is genuinely occupied (capped at ±25).
        if let Some(gt) = war.target_town {
            if war.occupied_towns.contains(&gt) {
                war.war_goal_score = (war.war_goal_score + 3).clamp(-25, 25);
            }
        }

        war.war_exhaustion_atk = war.war_exhaustion_atk.saturating_add(atk_econ_we).min(100);
        war.war_exhaustion_def = war.war_exhaustion_def.saturating_add(def_econ_we).min(100);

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
        // Stalemate timeout scales with map size and pauses while armies are actively marching or besieging (`B-10`)!
        let stalemate_years: u32 = match world.rules.map_size {
            crate::types::WorldSize::Vast => 7,
            crate::types::WorldSize::Colossal => 9,
            crate::types::WorldSize::Titanic => 12,
            _ => 5,
        };
        let active_campaign = world.sieges.iter().any(|s| s.war_id == war_id)
            || world
                .armies
                .iter()
                .any(|a| a.active && a.war_id == war_id && !a.soldiers.is_empty() && a.target_town.is_some());
        if !had_real_action && duration >= stalemate_years && !active_campaign {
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
        // Keep coalition allies active in multi-year wars (`P-4`)!
        let allies_to_check: Vec<TitleId> = world.active_wars[wi]
            .allies_atk
            .iter()
            .chain(world.active_wars[wi].allies_def.iter())
            .copied()
            .collect();
        for ally_r in allies_to_check {
            let ally_has_army = world
                .armies
                .iter()
                .any(|a| a.active && a.war_id == war_id && a.realm_id == ally_r);
            if !ally_has_army {
                let is_atk_ally = world.active_wars[wi].allies_atk.contains(&ally_r);
                remuster_requests.push((
                    ally_r,
                    war_id,
                    if is_atk_ally { target_town_opt } else { None },
                ));
            }
        }
    }

    for (wid, outcome) in wars_to_end {
        end_war(world, wid, outcome);
    }

    // 3b. Allied Separate Peace: an allied realm whose capital fell OR whose side hit war_exhaustion >= 80
    //     signs a separate peace, withdraws its armies, and seals a truce with the opposing primary!
    let mut separate_peaces: Vec<(WarId, TitleId, TitleId, bool, Option<crate::id::ChronicleId>)> =
        Vec::new();
    for w in &world.active_wars {
        let Some(&p_atk) = w.attackers.first() else {
            continue;
        };
        let Some(&p_def) = w.defenders.first() else {
            continue;
        };
        for &ally in &w.allies_atk {
            let cap_fallen = world
                .title(ally)
                .and_then(|t| t.capital_town.or(t.town_id))
                .is_some_and(|c| w.occupied_towns.contains(&c));
            if cap_fallen || w.war_exhaustion_atk >= 80 {
                separate_peaces.push((w.id, ally, p_def, true, w.origin_chronicle_id));
            }
        }
        for &ally in &w.allies_def {
            let cap_fallen = world
                .title(ally)
                .and_then(|t| t.capital_town.or(t.town_id))
                .is_some_and(|c| w.occupied_towns.contains(&c));
            if cap_fallen || w.war_exhaustion_def >= 80 {
                separate_peaces.push((w.id, ally, p_atk, false, w.origin_chronicle_id));
            }
        }
    }
    for (wid, ally, opposing_primary, was_atk_ally, war_origin) in separate_peaces {
        if let Some(w) = world.active_wars.iter_mut().find(|w| w.id == wid) {
            if was_atk_ally {
                w.allies_atk.retain(|&r| r != ally);
            } else {
                w.allies_def.retain(|&r| r != ally);
            }
        }
        let ally_armies: Vec<ArmyId> = world
            .armies
            .iter()
            .filter(|a| a.active && a.war_id == wid && a.realm_id == ally)
            .map(|a| a.id)
            .collect();
        for aid in ally_armies {
            crate::siege::lift_sieges_for_army(world, aid);
            disband_army(world, aid);
        }
        seal_truce(
            world,
            ally,
            opposing_primary,
            TRUCE_DURATION_YEARS,
            "Separate peace".to_string(),
        );
        let ally_name = world
            .title(ally)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "An ally".to_string());
        let opp_name = world
            .title(opposing_primary)
            .map(|t| t.name.clone())
            .unwrap_or_else(|| "its foe".to_string());
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::War,
            true,
            format!("{} signed a separate peace with {}", ally_name, opp_name),
            "War exhaustion or the fall of its capital forced the allied realm out of the conflict."
                .to_string(),
            world.title(ally).and_then(|t| t.capital_town.or(t.town_id)),
            None,
            Vec::new(),
            war_origin,
        );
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
                        let camp_id = world.camps[ci].id;
                        world.camps[ci].hired_by = Some(rid);
                        let _ = crate::economy::transfer_town_camp_gold(world, cap_id, camp_id, 25, true);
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
            let seized = world.town(cmd_town).map(|t| t.treasury.min(20)).unwrap_or(0);
            if let Some(t) = world.town_mut(cmd_town) {
                t.treasury = t.treasury.saturating_sub(seized);
                t.unrest = t.unrest.saturating_add(16).min(100);
                t.garrison_strength = t.garrison_strength.saturating_sub(4).max(1);
            }
            if let Some(ord) = world.orders.get_mut(oi) {
                ord.treasury = ord.treasury.saturating_add(seized);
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
                "The insolvent commandery failed to pay the Holy Order's upkeep, sparking armed seizures.".to_string(),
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
        // Crushing an urban riot seizes dissident war chest (conserved!) & raises pacification dread.
        t.rebel_organization = 0;
        let seized = t.rebel_war_chest;
        t.rebel_war_chest = 0;
        t.treasury = t.treasury.saturating_add(seized);
        t.pacification_dread = t.pacification_dread.saturating_add(45).min(100);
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
    let p_start = world.first_alive_person.min(world.people.len());
    let candidates: Vec<(PersonId, TownId, TownId, u32)> = world
        .people[p_start..]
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
            let _ = crate::economy::transfer_person_town_gold(world, pid, captor_town, ransom, true);
        } else if can_pay_town {
            let _ = crate::economy::transfer_town_gold(world, home_town, captor_town, ransom);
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

/// Estimates a sovereign realm's effective military power including active allies
/// (`Alliance` / `Federation` for offensive & defensive; `DefensivePact` for defensive).
pub fn realm_coalition_military_power(
    world: &SimWorld,
    realm_id: TitleId,
    defensive: bool,
) -> u32 {
    let top = crate::titles::top_liege(world, realm_id);
    let own_power: u32 = crate::titles::realm_towns(world, top)
        .iter()
        .filter_map(|&tid| world.town(tid))
        .map(|tw| tw.garrison_strength as u32 + 12 + (tw.gear_tier as u32) * 4)
        .sum();

    let mut ally_power: u32 = 0;
    let mut counted = BTreeSet::new();
    counted.insert(top);
    for pact in &world.pacts {
        let qualifies = match pact.kind {
            PactKind::Alliance | PactKind::Federation => true,
            PactKind::DefensivePact => defensive,
            _ => false,
        };
        if !qualifies {
            continue;
        }
        let other = if pact.realm_a == top {
            Some(pact.realm_b)
        } else if pact.realm_b == top {
            Some(pact.realm_a)
        } else {
            None
        };
        if let Some(ally) = other {
            if counted.insert(ally)
                && world
                    .title(ally)
                    .is_some_and(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none())
            {
                let pwr: u32 = crate::titles::realm_towns(world, ally)
                    .iter()
                    .filter_map(|&tid| world.town(tid))
                    .map(|tw| tw.garrison_strength as u32 + 12 + (tw.gear_tier as u32) * 4)
                    .sum();
                ally_power = ally_power.saturating_add(pwr);
            }
        }
    }
    let ally_weight = if defensive { 75 } else { 55 };
    own_power.saturating_add((ally_power * ally_weight) / 100)
}

/// Evaluates whether an AI realm should realistically start an offensive war against `def`:
/// blocks attacking pact partners, avoids bankrupt/plagued/exhausted suicides, and weighs
/// both coalitions' military strength tuned by the ruler's Brave/Cautious personality.
pub fn is_war_profitable_for_ai(
    world: &SimWorld,
    atk: TitleId,
    def: TitleId,
    war_type: WarType,
) -> bool {
    let atk_top = crate::titles::top_liege(world, atk);
    let def_top = crate::titles::top_liege(world, def);
    if atk_top == def_top {
        return false;
    }
    // Never randomly backstab an active Alliance, Non-Aggression, Defensive Pact, or Federation!
    let has_blocking_pact = world.pacts.iter().any(|p| {
        matches!(
            p.kind,
            PactKind::Alliance
                | PactKind::NonAggression
                | PactKind::DefensivePact
                | PactKind::Federation
        ) && ((p.realm_a == atk_top && p.realm_b == def_top)
            || (p.realm_a == def_top && p.realm_b == atk_top))
    });
    if has_blocking_pact {
        return false;
    }

    // Economic, food & health readiness of attacker's capital
    if let Some(cap_id) = crate::titles::realm_capital_town(world, atk_top) {
        if let Some(cap) = world.town(cap_id) {
            let pop = (cap.residents.len() as u32).max(1);
            let food = cap.granary_food
                + cap.stockpiles[GoodKind::Grain as usize]
                + cap.stockpiles[GoodKind::Bread as usize]
                + cap.stockpiles[GoodKind::Fish as usize];
            if cap.plague_id.is_some()
                || cap.war_exhaustion >= 40
                || cap.treasury < 30
                || cap.debt_total > cap.treasury.saturating_add(120)
                || food < pop.saturating_mul(2).max(12)
            {
                return false;
            }
        }
    }

    let atk_coalition = realm_coalition_military_power(world, atk_top, false);
    let def_coalition = realm_coalition_military_power(world, def_top, true).max(1);
    let brave = world
        .title(atk_top)
        .and_then(|t| t.holder)
        .and_then(|h| world.person(h))
        .map(|p| p.mind.brave_vs_cautious)
        .unwrap_or(0);
    let ratio_needed: u32 = if brave < -20 {
        125
    } else if brave > 25 || matches!(war_type, WarType::HolyWar | WarType::MythicSiteWar) {
        85
    } else {
        95
    };
    // Regional Struggle phase modifies regional war desire:
    // `Hostility` boosts war desire (+25% -> lower threshold), `Conciliation` cuts it (-50% -> stricter threshold)!
    let struggle_phase = crate::titles::realm_capital_town(world, def_top)
        .and_then(|cid| world.town(cid))
        .map(|t| world.tile(t.center.0, t.center.1).region_id)
        .and_then(|rid| crate::struggles::active_struggle_phase_for_region(world, rid));
    let mut eff_ratio = match struggle_phase {
        Some(crate::types::StrugglePhase::Hostility) => (ratio_needed * 80) / 100,
        Some(crate::types::StrugglePhase::Conciliation) => (ratio_needed * 150) / 100,
        _ => ratio_needed,
    };
    // Counter-revolutionary bias: neighboring FeudalMonarchy crowns slightly favor opportunistic wars
    // against fragile PeasantCommune realms (still strictly gated by treasury, food, & coalition power!).
    let atk_is_monarchy = world
        .title(atk_top)
        .is_some_and(|t| t.government == GovernmentForm::FeudalMonarchy);
    let def_is_commune = world
        .title(def_top)
        .is_some_and(|t| t.government == GovernmentForm::PeasantCommune);
    if atk_is_monarchy && def_is_commune {
        eff_ratio = (eff_ratio * 85) / 100;
    }
    atk_coalition.saturating_mul(100) >= def_coalition.saturating_mul(eff_ratio)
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
    // Scale seasonal organic war chance by Regional Struggle phase (+25% Hostility, -50% Conciliation)!
    let has_hostility_struggle = world.struggles.iter().any(|s| {
        s.phase == crate::types::StrugglePhase::Hostility
    });
    let base_war_chance = if has_hostility_struggle { 20 } else { 16 };
    if !world.rng.chance_pct(base_war_chance) {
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
    if (ambitious as i16) + (brave as i16) < -15 {
        return; // Content & Cautious rulers prefer peace!
    }

    // Prefer coveting a known rival's Mythic Site if mysticism allows mythic!
    if world.rules.mysticism.allows_mythic() {
        let mythic_target = world.mythic_sites.iter().find_map(|s| {
            let tid = s.controlling_town?;
            let def_top = crate::titles::top_liege(world, world.town(tid)?.barony_title);
            if def_top != atk
                && is_war_profitable_for_ai(world, atk, def_top, WarType::MythicSiteWar)
                && can_start_or_join_war(world, atk, def_top, WarType::MythicSiteWar).is_ok()
            {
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

    // Otherwise check known reachable rival realms ordered by effective travel distance!
    let atk_cap_for_dist = world.title(atk).and_then(|t| t.capital_town.or(t.town_id));
    let atk_is_monarchy = world
        .title(atk)
        .is_some_and(|t| t.government == GovernmentForm::FeudalMonarchy);
    let mut sorted_defs: Vec<(u32, TitleId)> = indep_realms
        .iter()
        .copied()
        .filter(|&d| d != atk)
        .map(|d| {
            let dcap = world.title(d).and_then(|t| t.capital_town.or(t.town_id));
            let mut dist = match (atk_cap_for_dist, dcap) {
                (Some(ac), Some(dc)) => crate::diplomacy::effective_travel_distance(world, ac, dc),
                _ => 999,
            };
            // Counter-revolutionary target priority for FeudalMonarchy against neighboring PeasantCommune!
            if atk_is_monarchy
                && world
                    .title(d)
                    .is_some_and(|t| t.government == GovernmentForm::PeasantCommune)
            {
                dist = dist.saturating_sub(20);
            }
            (dist, d)
        })
        .collect();
    sorted_defs.sort_by_key(|&(dist, tid)| (dist, tid));

    let max_war_dist: u32 = match world.rules.map_size {
        crate::types::WorldSize::Small
        | crate::types::WorldSize::Standard
        | crate::types::WorldSize::Grand => 115,
        crate::types::WorldSize::Vast => 240,
        crate::types::WorldSize::Colossal => 440,
        crate::types::WorldSize::Titanic => 780,
    };
    for (eff_dist, def) in sorted_defs {
        if eff_dist > max_war_dist {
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
        // During Regional Struggle `Conciliation`, cut regional border war desire by 50%!
        let def_region_phase = target_town
            .and_then(|tid| world.town(tid))
            .map(|t| world.tile(t.center.0, t.center.1).region_id)
            .and_then(|rid| crate::struggles::active_struggle_phase_for_region(world, rid));
        if def_region_phase == Some(crate::types::StrugglePhase::Conciliation)
            && !world.rng.chance_pct(50)
        {
            continue;
        }
        if is_war_profitable_for_ai(world, atk, def, wtype)
            && can_start_or_join_war(world, atk, def, wtype).is_ok()
        {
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
        .chain(members)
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
        let camp_treasury = world
            .camps
            .get_mut(camp_id.index())
            .map(|c| {
                c.active = false;
                std::mem::take(&mut c.treasury)
            })
            .unwrap_or(0);
        if camp_treasury > 0 {
            if let Some(t) = world.town_mut(target_town) {
                t.treasury = t.treasury.saturating_add(camp_treasury);
            }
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
        let is_foreign_war = is_external_war_type(world.active_wars[wi].war_type);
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
    for wid in emptied_wars {
        end_war(world, wid, WarOutcome::Invalidated);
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
    let fac_start = world.first_active_faction.min(world.factions.len());
    for (off, fac) in world.factions[fac_start..].iter().enumerate() {
        let fi = fac_start + off;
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
