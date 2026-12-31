//! Internal Politics: 4 Unified Factions (Independence, Claimant, Liberty Charter, Regency Coup),
//! 5-Seat Working Councils, Feudal Contracts, Regencies, Vassal Border Wars (`Low` Crown Authority),
//! Zero-Tyranny AI Traitor Revocation, and Non-State Actors (Guilds, Holy Orders, Mercenary/Adventurer/Outlaw Camps).
//! Owned in Wave 2B by `sim-politics`.

use crate::id::{CampId, FactionId, GuildId, OrderId, PersonId, TitleId, TownId};
use crate::types::{
    text, ActivityMode, AuthorityLevel, CampKind, ChronicleCategory, ContractKind, CouncilSeat,
    Doctrine, Faction, FactionKind, GovernmentForm, Guild, GuildKind, HolyOrder, LandlessCamp,
    ObligationLevel, OrderKind, OutcastKind, SocialRole, SpecialRight, TechId, TitleTier, Trait,
    VisualScene, VisualSceneKind, WarType,
};
use crate::world::SimWorld;
use std::collections::BTreeSet;

/// Generates a rich thematic medieval bandit company name (NEVER `"Road Bandits #49"`!),
/// combining local geography/origin town, adjectives, and outlaw nouns with deterministic RNG.
pub fn generate_bandit_company_name(world: &mut SimWorld, origin_town: TownId) -> String {
    let adjectives = [
        "Blackbriar",
        "Redwater",
        "Hollow Pine",
        "Ashwood",
        "Ironroot",
        "Crowfoot",
        "Thornwood",
        "Duskmarsh",
        "Greycrag",
        "Gallowhill",
        "Bramble",
        "Frostfen",
        "Shatterstone",
        "Wolfjaw",
        "Mireborn",
        "Cindervale",
    ];
    let nouns = [
        "Outlaws",
        "Toll-Takers",
        "Freebooters",
        "Highwaymen",
        "Brigands",
        "Reavers",
        "Cutthroats",
        "Marauders",
        "Footpads",
        "Raiders",
        "Poachers",
        "Waylayers",
    ];
    let origin_name = world
        .town(origin_town)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "Borderland".to_string());

    for attempt in 0..16 {
        let candidate = if attempt % 3 == 0 {
            let adj = adjectives[world.rng.gen_range_usize(adjectives.len())];
            let noun = nouns[world.rng.gen_range_usize(nouns.len())];
            format!("The {} {}", adj, noun)
        } else if attempt % 3 == 1 {
            let noun = nouns[world.rng.gen_range_usize(nouns.len())];
            format!("{} {}", origin_name, noun)
        } else {
            let adj = adjectives[world.rng.gen_range_usize(adjectives.len())];
            let noun = nouns[world.rng.gen_range_usize(nouns.len())];
            format!("{} {}", adj, noun)
        };
        let taken = world
            .camps
            .iter()
            .any(|c| c.name.eq_ignore_ascii_case(&candidate));
        if !taken {
            return candidate;
        }
    }
    let adj = adjectives[world.rng.gen_range_usize(adjectives.len())];
    let noun = nouns[world.rng.gen_range_usize(nouns.len())];
    format!("The {} {} of {}", adj, noun, origin_name)
}

/// Daily cleanup of 0-member `LandlessCamp`s and `LandlessDomicile`s (`world.rs` daily tick):
/// deactivates any empty camp/domicile and conserves 100% of any leftover treasury into the
/// nearest living town (or `total_destroyed_gold` if no living town exists).
pub fn prune_empty_landless_camps(world: &mut SimWorld) {
    let camp_start = world.first_active_camp.min(world.camps.len());
    for c_idx in camp_start..world.camps.len() {
        if !world.camps[c_idx].active {
            continue;
        }
        let live_members: Vec<PersonId> = world.camps[c_idx]
            .members
            .iter()
            .copied()
            .filter(|&pid| world.person(pid).is_some_and(|p| p.alive))
            .collect();
        world.camps[c_idx].members = live_members;
        if world.camps[c_idx].members.is_empty() {
            let leftover = world.camps[c_idx].treasury;
            let c_tile = world.camps[c_idx].tile;
            world.camps[c_idx].treasury = 0;
            world.camps[c_idx].active = false;
            world.camps[c_idx].hired_by = None;
            world.camps[c_idx].active_contract = None;
            if leftover > 0 {
                if let Some(nearest) = world
                    .towns
                    .iter()
                    .filter(|t| t.alive)
                    .min_by_key(|t| crate::travel::chebyshev_dist(t.center, c_tile))
                    .map(|t| t.id)
                {
                    if let Some(tw) = world.town_mut(nearest) {
                        tw.treasury = tw.treasury.saturating_add(leftover);
                    }
                } else {
                    world.economy_ledger.total_destroyed_gold = world
                        .economy_ledger
                        .total_destroyed_gold
                        .saturating_add(leftover as u64);
                }
            }
        }
    }

    for d_idx in 0..world.domiciles.len() {
        if !world.domiciles[d_idx].active {
            continue;
        }
        let live_members: Vec<PersonId> = world.domiciles[d_idx]
            .members
            .iter()
            .copied()
            .filter(|&pid| world.person(pid).is_some_and(|p| p.alive))
            .collect();
        world.domiciles[d_idx].members = live_members;
        if world.domiciles[d_idx].members.is_empty() {
            let leftover = world.domiciles[d_idx].treasury;
            let d_tile = world.domiciles[d_idx].tile;
            world.domiciles[d_idx].treasury = 0;
            world.domiciles[d_idx].active = false;
            if leftover > 0 {
                if let Some(nearest) = world
                    .towns
                    .iter()
                    .filter(|t| t.alive)
                    .min_by_key(|t| crate::travel::chebyshev_dist(t.center, d_tile))
                    .map(|t| t.id)
                {
                    if let Some(tw) = world.town_mut(nearest) {
                        tw.treasury = tw.treasury.saturating_add(leftover);
                    }
                } else {
                    world.economy_ledger.total_destroyed_gold = world
                        .economy_ledger
                        .total_destroyed_gold
                        .saturating_add(leftover as u64);
                }
            }
        }
    }
}

/// Seasonal natural revolt cooldown & conserved rebel war chest engine (`world.rs::step_season_internal`):
/// - Decays `pacification_dread` by 5 every Spring.
/// - High `unrest` + low `pacification_dread` grows `rebel_organization` & funds `rebel_war_chest`
///   via conserved transfers from unhappy adult residents (`person.wealth -> town.rebel_war_chest`).
/// - High `pacification_dread >= 40` suppresses repeat uprisings & decays `rebel_organization`.
/// - Differentiates Simmering Resistance, Bread Riot, and Armed Uprising (with conserved appeasement).
pub fn step_season_revolt_pressure(world: &mut SimWorld, town_id: TownId) {
    let Some((
        alive,
        unrest,
        mut dread,
        mut org,
        mut chest,
        granary_food,
        starve_seasons,
        food_bp,
        in_riot,
        in_revolt,
        barony_title,
        tname,
        tile,
        residents,
    )) = world.town(town_id).map(|tw| {
        (
            tw.alive,
            tw.unrest,
            tw.pacification_dread,
            tw.rebel_organization,
            tw.rebel_war_chest,
            tw.granary_food,
            tw.consecutive_starve_seasons,
            tw.food_price_bp,
            tw.in_riot,
            tw.in_revolt,
            tw.barony_title,
            tw.name.clone(),
            tw.center,
            tw.residents.clone(),
        )
    }) else {
        return;
    };
    if !alive {
        return;
    }

    // 1. Annual Spring pacification dread decay (-5)
    if world.clock.season == crate::types::Season::Spring {
        dread = dread.saturating_sub(5);
    }

    // 2. High pacification dread (>= 40) suppresses repeat uprisings and erodes rebel organization
    if dread >= 40 {
        org = org.saturating_sub(6);
        if let Some(tw) = world.town_mut(town_id) {
            tw.pacification_dread = dread;
            tw.rebel_organization = org;
            if tw.in_riot && unrest < 75 {
                tw.in_riot = false;
            }
        }
        return;
    }

    let top = crate::titles::top_liege(world, barony_title);
    let ruler_opt = world
        .title(top)
        .and_then(|t| t.holder)
        .or_else(|| world.title(barony_title).and_then(|t| t.holder));

    // 3. Moderate/high unrest + low dread grows rebel_organization & collects conserved war-chest coins
    if unrest >= 45 {
        let growth: u8 = if unrest >= 75 {
            14
        } else if unrest >= 60 {
            10
        } else {
            6
        };
        let dread_drag = dread / 8;
        org = org.saturating_add(growth.saturating_sub(dread_drag)).min(100);

        // Unhappy adult residents donate 1..=3g (conserved! person.wealth -> town.rebel_war_chest)
        let mut donors = 0usize;
        for &pid in &residents {
            if donors >= 3 {
                break;
            }
            let can_donate = Some(pid) != ruler_opt
                && Some(pid) != world.inhabited_person
                && world.person(pid).is_some_and(|p| {
                    p.alive
                        && p.age >= 18
                        && p.wealth >= 4
                        && !crate::people::is_imprisoned(world, pid)
                        && matches!(
                            p.role,
                            SocialRole::Commoner { .. } | SocialRole::Burgher { .. }
                        )
                });
            if can_donate {
                let gift = world
                    .person(pid)
                    .map(|p| (p.wealth / 12).clamp(1, 3))
                    .unwrap_or(1);
                if let Some(p) = world.person_mut(pid) {
                    p.wealth = p.wealth.saturating_sub(gift);
                }
                chest = chest.saturating_add(gift);
                donors += 1;
            }
        }
    } else {
        // Calm town: rebel organization gradually dissipates; return small chest to treasury if org hits 0
        org = org.saturating_sub(8);
        if org == 0 && chest > 0 {
            if let Some(tw) = world.town_mut(town_id) {
                tw.treasury = tw.treasury.saturating_add(chest);
            }
            chest = 0;
        }
    }

    if let Some(tw) = world.town_mut(town_id) {
        tw.pacification_dread = dread;
        tw.rebel_organization = org;
        tw.rebel_war_chest = chest;
    }

    // 4. Differentiate outcomes: Armed Uprising vs Bread Riot vs Simmering Resistance
    let acute_food_deficit = granary_food < 10 || starve_seasons > 0 || food_bp >= 220;
    if org >= 70 && (chest >= 10 || unrest >= 85) && !in_revolt {
        // Check if crown appeases/concedes (cautious ruler or High taxes lowered)
        let crown_high_tax = world
            .title(top)
            .is_some_and(|t| t.tax_law == ObligationLevel::High);
        let ruler_cautious = ruler_opt.is_some_and(|rid| {
            world.inhabited_person != Some(rid)
                && world.person(rid).is_some_and(|p| {
                    p.mind.brave_vs_cautious < -10 || p.traits.contains(&Trait::Cautious)
                })
        });
        if crown_high_tax && ruler_cautious {
            // Appeasement: lower taxes, drain rebel_organization, return war chest to town treasury (100% conserved!)
            let cur_year = world.clock.year;
            if let Some(rt) = world.title_mut(top) {
                rt.tax_law = ObligationLevel::Normal;
                rt.last_law_change_year = cur_year;
            }
            if let Some(tw) = world.town_mut(town_id) {
                tw.treasury = tw.treasury.saturating_add(tw.rebel_war_chest);
                tw.rebel_war_chest = 0;
                tw.rebel_organization = 0;
                tw.unrest = tw.unrest.saturating_sub(20);
                tw.in_revolt = false;
            }
            let _ = refresh_town_unrest_breakdown(
                world,
                town_id,
                Some("Crown appeased rebels by cutting taxes"),
            );
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Politics,
                false,
                format!("Tax concessions averted an Armed Uprising in {}", tname),
                format!(
                    "Crown lowered taxes before organized dissidents ({}% org, {}g war chest) rose in arms.",
                    org, chest
                ),
                Some(town_id),
                Some(tile),
                ruler_opt.into_iter().collect(),
                None,
            );
        } else {
            // Armed Uprising!
            if let Some(tw) = world.town_mut(town_id) {
                tw.in_revolt = true;
                tw.unrest = tw.unrest.saturating_add(8).min(100);
            }
            let note = format!(
                "Armed Uprising ({}% rebel org, {}g war chest)",
                org, chest
            );
            let reasons = refresh_town_unrest_breakdown(world, town_id, Some(&note));
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Politics,
                true,
                format!("Armed Uprising broke out in {}!", tname),
                format!(
                    "Clandestine dissidents ({}% organization, {}g war chest) rose in arms (drivers: {}).",
                    org,
                    chest,
                    reasons.join("; ")
                ),
                Some(town_id),
                Some(tile),
                ruler_opt.into_iter().collect(),
                None,
            );
        }
    } else if acute_food_deficit && unrest >= 70 && !in_riot {
        // Bread Riot!
        if let Some(tw) = world.town_mut(town_id) {
            tw.in_riot = true;
            tw.granary_food = tw.granary_food.saturating_sub(3);
            tw.pacification_dread = tw.pacification_dread.saturating_add(18).min(100);
        }
        let reasons = refresh_town_unrest_breakdown(world, town_id, Some("Acute food shortage bread riot"));
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Politics,
            false,
            format!("Bread Riot erupted in {}", tname),
            format!(
                "Acute food shortage ({} food, bread {:.2}x) sparked rioting (drivers: {}).",
                granary_food,
                food_bp as f32 / 100.0,
                reasons.join("; ")
            ),
            Some(town_id),
            Some(tile),
            ruler_opt.into_iter().collect(),
            None,
        );
    } else if unrest >= 45 && org >= 20 {
        // Simmering Resistance
        let note = format!("Simmering resistance ({}% org, {}g war chest)", org, chest);
        let _ = refresh_town_unrest_breakdown(world, town_id, Some(&note));
    }
}

// ============================================================================
// Wave 6 Locked #contract Cross-Module Helpers (Council Bonuses & Guild Bounties)
// ============================================================================

/// Returns the percentage bonus (`0..=25`) granted by `realm_id`'s staffed `CouncilSeat`.
/// Callers: `Marshal` -> `war.rs`, `Steward` -> `economy.rs`/`buildings.rs`,
/// `Chancellor` -> `diplomacy.rs`, `Spymaster` -> `intrigue.rs`, `CourtChaplain` -> `culture_faith.rs`.
pub fn council_seat_bonus_pct(
    world: &SimWorld,
    realm_id: TitleId,
    seat: CouncilSeat,
) -> i32 {
    let top = crate::titles::top_liege(world, realm_id);
    let Some(cid) = world.title(top).and_then(|t| t.council.get(seat)) else {
        return 0;
    };
    let Some(p) = world.person(cid) else {
        return 0;
    };
    if !p.alive || p.age < 16 || crate::people::is_imprisoned(world, cid) {
        return 0;
    }
    let raw_skill: i32 = match seat {
        CouncilSeat::Marshal => ((p.skills.combat as i32) + (p.skills.leadership as i32)) / 2,
        CouncilSeat::Steward => ((p.skills.trading as i32) + (p.skills.farming as i32)) / 2,
        CouncilSeat::Chancellor => p.skills.diplomacy as i32,
        CouncilSeat::Spymaster => p.skills.intrigue as i32,
        CouncilSeat::CourtChaplain => p.skills.scholarship as i32,
    };
    (raw_skill / 4).clamp(2, 25)
}

/// Returns the active Guild import bounty `GoodKind` (`IronOre` or `Wool`) needed by `town_id`
/// if a local Guild chapter has `>= 15g` in its chest and the town has 0 stockpile of that good.
/// Callers: `trade.rs` claims bounties on caravan delivery.
pub fn active_guild_import_bounty(
    world: &SimWorld,
    town_id: TownId,
) -> Option<crate::types::GoodKind> {
    let tw = world.town(town_id)?;
    if !tw.alive {
        return None;
    }
    let needs_iron = tw.stockpiles[crate::types::GoodKind::IronOre as usize] == 0;
    let needs_wool = tw.stockpiles[crate::types::GoodKind::Wool as usize] == 0;
    if !needs_iron && !needs_wool {
        return None;
    }
    for g in &world.guilds {
        if g.treasury < 15 || !g.chapters.contains(&town_id) {
            continue;
        }
        match g.kind {
            GuildKind::SmithsAndMasons if needs_iron => return Some(crate::types::GoodKind::IronOre),
            GuildKind::WeaversAndArtisans if needs_wool => return Some(crate::types::GoodKind::Wool),
            GuildKind::Merchants => {
                if needs_iron {
                    return Some(crate::types::GoodKind::IronOre);
                }
                if needs_wool {
                    return Some(crate::types::GoodKind::Wool);
                }
            }
            _ => {}
        }
    }
    None
}

// ============================================================================
// Powerful Vassal Classifier & Council Management
// ============================================================================

/// Returns `true` if `person_id` is one of the top 2-3 most powerful vassals of `realm_id`
/// (incurring the `-25`/`-30 Wants seat on council` opinion penalty if snubbed).
pub fn is_powerful_vassal(world: &SimWorld, realm_id: TitleId, person_id: PersonId) -> bool {
    let top = crate::titles::top_liege(world, realm_id);
    if world.title(top).and_then(|t| t.holder) == Some(person_id) {
        return false;
    }
    let vassal_titles = crate::titles::realm_vassal_titles(world, top);
    let mut scores_by_person: std::collections::BTreeMap<PersonId, u32> =
        std::collections::BTreeMap::new();
    for vt in vassal_titles {
        let Some(vh) = world.title(vt).and_then(|t| t.holder) else {
            continue;
        };
        if !world.person(vh).is_some_and(|p| p.alive && p.age >= 16) {
            continue;
        }
        let towns = crate::titles::subordinate_towns(world, vt);
        let power: u32 = towns
            .iter()
            .filter_map(|&tid| world.town(tid))
            .map(|tw| 100 + tw.garrison_strength as u32 + (tw.treasury / 12))
            .sum();
        *scores_by_person.entry(vh).or_insert(0) += power.max(50);
    }
    if !scores_by_person.contains_key(&person_id) {
        return false;
    }
    let mut ranked: Vec<(u32, PersonId)> = scores_by_person
        .into_iter()
        .map(|(pid, sc)| (sc, pid))
        .collect();
    ranked.sort_by_key(|&(sc, pid)| (std::cmp::Reverse(sc), pid.0));
    let cap = if ranked.len() <= 4 { 2 } else { 3 };
    ranked.iter().take(cap).any(|&(_, pid)| pid == person_id)
}

/// Evaluates and staffs the 5-Seat Working Council for `realm_id` (Marshal, Steward, Spymaster,
/// Court Chaplain, Chancellor), honoring `SpecialRight::GuaranteedCouncilSeat` and Powerful Vassals.
pub fn refresh_realm_council(world: &mut SimWorld, realm_id: TitleId) {
    let Some((holder_id, current_council, faith_opt)) = world.title(realm_id).map(|t| {
        let f = t.holder.and_then(|h| world.person(h)).and_then(|p| p.faith_id);
        (t.holder, t.council.clone(), f)
    }) else {
        return;
    };
    let Some(sovereign) = holder_id else {
        return;
    };
    if world.inhabited_person == Some(sovereign) {
        // Only clear dead/imprisoned seats for player-inhabited ruler; let player choose replacements
        for seat in CouncilSeat::ALL {
            if let Some(cid) = current_council.get(seat) {
                let valid = world.person(cid).is_some_and(|p| {
                    p.alive && p.age >= 16 && !crate::people::is_imprisoned(world, cid)
                });
                if !valid {
                    if let Some(t) = world.title_mut(realm_id) {
                        t.council.set(seat, None);
                    }
                }
            }
        }
        return;
    }

    // Collect eligible living adult candidates in the realm
    let mut candidates: BTreeSet<PersonId> = BTreeSet::new();
    for vt in crate::titles::realm_vassal_titles(world, realm_id) {
        if let Some(vh) = world.title(vt).and_then(|t| t.holder) {
            if vh != sovereign
                && world.person(vh).is_some_and(|p| {
                    p.alive && p.age >= 16 && !crate::people::is_imprisoned(world, vh)
                })
            {
                candidates.insert(vh);
            }
        }
    }
    if let Some(cap) = crate::titles::realm_capital_town(world, realm_id) {
        if let Some(tw) = world.town(cap) {
            for &pid in &tw.residents {
                if pid != sovereign
                    && world.person(pid).is_some_and(|p| {
                        p.alive && p.age >= 16 && !crate::people::is_imprisoned(world, pid)
                    })
                {
                    candidates.insert(pid);
                }
            }
        }
    }

    let mut assigned: BTreeSet<PersonId> = BTreeSet::new();
    let mut next_council = current_council;

    // Validate existing holders first
    for seat in CouncilSeat::ALL {
        if let Some(cid) = next_council.get(seat) {
            let valid = cid != sovereign
                && world.person(cid).is_some_and(|p| {
                    p.alive
                        && p.age >= 16
                        && !p.traitor_revocation_cause
                        && !crate::people::is_imprisoned(world, cid)
                })
                && assigned.insert(cid);
            if !valid {
                next_council.set(seat, None);
            }
        }
    }

    // Fill vacant seats deterministically weighing GuaranteedCouncilSeat, Powerful Vassals, and skill
    for seat in CouncilSeat::ALL {
        if next_council.get(seat).is_some() {
            continue;
        }
        let best = candidates
            .iter()
            .copied()
            .filter(|cid| !assigned.contains(cid))
            .max_by_key(|&cid| {
                let p = world.person(cid).unwrap();
                let skill: i32 = match seat {
                    CouncilSeat::Marshal => (p.skills.combat as i32) + (p.skills.leadership as i32),
                    CouncilSeat::Steward => (p.skills.trading as i32) + (p.skills.farming as i32),
                    CouncilSeat::Spymaster => (p.skills.intrigue as i32) * 2,
                    CouncilSeat::CourtChaplain => {
                        (p.skills.scholarship as i32) * 2
                            + if matches!(p.role, SocialRole::Clergy { .. }) {
                                45
                            } else {
                                0
                            }
                            + if p.faith_id == faith_opt && faith_opt.is_some() {
                                25
                            } else {
                                0
                            }
                    }
                    CouncilSeat::Chancellor => {
                        (p.skills.diplomacy as i32) * 2 + (p.skills.leadership as i32) / 2
                    }
                };
                let guaranteed = crate::titles::primary_title(world, cid)
                    .and_then(|pt| world.title(pt))
                    .and_then(|t| t.vassal_contract.as_ref())
                    .is_some_and(|c| c.rights.contains(&SpecialRight::GuaranteedCouncilSeat));
                let pv_bonus = if guaranteed {
                    120
                } else if is_powerful_vassal(world, realm_id, cid) {
                    55
                } else {
                    0
                };
                let op = crate::people::compute_opinion_breakdown(world, cid, sovereign).total as i32;
                let loyalty = if seat == CouncilSeat::Spymaster {
                    op.clamp(-50, 50)
                } else {
                    op / 3
                };
                (skill + pv_bonus + loyalty, std::cmp::Reverse(cid.0))
            });
        if let Some(pick) = best {
            next_council.set(seat, Some(pick));
            assigned.insert(pick);
        }
    }

    if let Some(t) = world.title_mut(realm_id) {
        t.council = next_council;
    }
}

// ============================================================================
// Amortized Daily Politics Bucket (`town_idx % 8 == bucket`)
// ============================================================================

/// Amortized daily politics bucket (`town_idx % 8 == bucket`):
/// - Staffs 5-seat Councils,
/// - Executes Zero-Tyranny AI Traitor Title Revocations & loyal replacements,
/// - Keeps internal town riots strictly internal (never bypassing `TownLockLedger`!).
///   Fast scrub of any dead, imprisoned, child, dissolved, Crown Domain, truced, or locked
///   faction leaders/members so `war_score_desync_truce_overlap_or_revolt_12yr == 0` holds at all ticks!
pub fn scrub_invalid_faction_members(world: &mut SimWorld) {
    let year = world.clock.year;
    let mut claimed: BTreeSet<TitleId> = BTreeSet::new();
    let fac_start = world.first_active_faction.min(world.factions.len());
    for f_idx in fac_start..world.factions.len() {
        if !world.factions[f_idx].active {
            continue;
        }
        let target_realm = world.factions[f_idx].target_realm;
        let kind = world.factions[f_idx].kind;
        let target_ok = world.title(target_realm).is_some_and(|t| {
            t.dissolved_year.is_none() && t.de_facto_liege.is_none() && t.holder.is_some()
        });
        if !target_ok {
            world.factions[f_idx].active = false;
            world.factions[f_idx].member_titles.clear();
            continue;
        }
        let target_holder = world.title(target_realm).and_then(|t| t.holder);
        let old_members: Vec<TitleId> = world.factions[f_idx]
            .member_titles
            .iter()
            .copied()
            .collect();
        let mut valid_members = BTreeSet::new();
        for mt in old_members {
            if is_vassal_eligible_for_faction(world, mt, target_realm, target_holder, kind, year)
                && claimed.insert(mt)
            {
                valid_members.insert(mt);
            }
        }
        world.factions[f_idx].member_titles = valid_members;
        if world.factions[f_idx].member_titles.is_empty() {
            world.factions[f_idx].active = false;
            continue;
        }
        let cur_leader = world.factions[f_idx].leader_id;
        let leader_ok = world.person(cur_leader).is_some_and(|p| {
            p.alive && p.age >= 16 && !crate::people::is_imprisoned(world, cur_leader)
        }) && world.factions[f_idx]
            .member_titles
            .iter()
            .any(|&mt| world.title(mt).and_then(|t| t.holder) == Some(cur_leader));
        if !leader_ok {
            if let Some(new_l) = world.factions[f_idx]
                .member_titles
                .iter()
                .find_map(|&mt| world.title(mt).and_then(|t| t.holder))
            {
                world.factions[f_idx].leader_id = new_l;
            } else {
                world.factions[f_idx].active = false;
            }
        }
    }
}

/// Builds and stores human-readable unrest drivers on `town.last_unrest_breakdown`
/// (bread prices, starvation, high taxes, guild strike, war exhaustion, noble estates, crowding, plague).
pub fn refresh_town_unrest_breakdown(
    world: &mut SimWorld,
    town_id: TownId,
    extra_reason: Option<&str>,
) -> Vec<String> {
    let Some(tw) = world.town(town_id) else {
        return Vec::new();
    };
    let top = crate::titles::top_liege(world, tw.barony_title);
    let tax_high = world
        .title(top)
        .is_some_and(|t| t.tax_law == ObligationLevel::High);

    let mut reasons: Vec<String> = Vec::new();
    if let Some(ex) = extra_reason {
        if !ex.is_empty() {
            reasons.push(ex.to_string());
        }
    }
    if tw.consecutive_starve_seasons > 0 || tw.granary_food < 15 {
        reasons.push(format!(
            "Starvation & empty granaries ({} food, {}s famine)",
            tw.granary_food, tw.consecutive_starve_seasons
        ));
    } else if tw.food_price_bp >= 150 {
        reasons.push(format!(
            "High bread prices ({:.2}x normal)",
            tw.food_price_bp as f32 / 100.0
        ));
    }
    if tax_high {
        reasons.push("High crown taxes".to_string());
    }
    if tw.guild_strike_active {
        reasons.push("Active guild strike".to_string());
    }
    if tw.war_exhaustion >= 25 || tw.under_siege.is_some() {
        reasons.push(format!("War exhaustion ({}%)", tw.war_exhaustion));
    }
    if tw.estate_share_bp >= 4500 {
        reasons.push(format!(
            "Noble land concentration ({}% estates)",
            tw.estate_share_bp / 100
        ));
    }
    if tw.crowding_bp >= 9500 {
        reasons.push(format!("Overcrowding ({}% capacity)", tw.crowding_bp / 100));
    }
    if tw.plague_id.is_some() || tw.plague_severity >= 15 {
        reasons.push("Plague panic".to_string());
    }
    if reasons.is_empty() && tw.unrest >= 25 {
        reasons.push("Local civic grievances".to_string());
    }
    reasons.truncate(5);
    if let Some(mtw) = world.town_mut(town_id) {
        mtw.last_unrest_breakdown = reasons.clone();
    }
    reasons
}

pub fn step_day_bucket(world: &mut SimWorld, bucket: usize) {
    if bucket == 0 {
        scrub_invalid_faction_members(world);
    }
    let town_count = world.towns.len();
    for t_idx in (bucket..town_count).step_by(8) {
        if !world.towns[t_idx].alive {
            continue;
        }
        let town_id = world.towns[t_idx].id;

        // Internal unrest / bread-riot check: strictly internal riot, NEVER flips realm_id!
        // Respects `pacification_dread >= 40` so suppressed towns don't riot non-stop every day.
        let (unrest, in_riot, under_siege, tax_high, has_legal_codes, dread) = {
            let tw = &world.towns[t_idx];
            let top = crate::titles::top_liege(world, tw.barony_title);
            let th = world
                .title(top)
                .is_some_and(|t| t.tax_law == ObligationLevel::High);
            (
                tw.unrest,
                tw.in_riot,
                tw.under_siege.is_some(),
                th,
                tw.known_techs.contains(&TechId::LegalCodes),
                tw.pacification_dread,
            )
        };
        if unrest >= 84 && !in_riot && dread < 40 {
            world.towns[t_idx].in_riot = true;
            world.towns[t_idx].pacification_dread =
                world.towns[t_idx].pacification_dread.saturating_add(16).min(100);
            crate::economy::destroy_gold_from_town(world, town_id, 15);
            let reasons = refresh_town_unrest_breakdown(world, town_id, None);
            let (tname, tile, food_bp, barony_tid, residents) = {
                let tw = &world.towns[t_idx];
                (
                    tw.name.clone(),
                    tw.center,
                    tw.food_price_bp,
                    tw.barony_title,
                    tw.residents.clone(),
                )
            };
            let top = crate::titles::top_liege(world, barony_tid);
            let target_ruler = world
                .title(top)
                .and_then(|t| t.holder)
                .or_else(|| world.title(barony_tid).and_then(|t| t.holder));
            let riot_leader = residents.into_iter().find(|&pid| {
                Some(pid) != target_ruler
                    && world.person(pid).is_some_and(|p| {
                        p.alive
                            && p.age >= 18
                            && matches!(
                                p.role,
                                SocialRole::Commoner { .. } | SocialRole::Burgher { .. }
                            )
                    })
            });
            let leader_str = riot_leader
                .map(|id| world.full_name(id))
                .unwrap_or_else(|| "Hungry townsfolk".to_string());
            let ruler_str = target_ruler
                .map(|id| world.full_name(id))
                .unwrap_or_else(|| "local authorities".to_string());
            let driver_text = if reasons.is_empty() {
                format!("Unrest hit {}% with bread at {:.2}x.", unrest, food_bp as f32 / 100.0)
            } else {
                reasons.join("; ")
            };
            let mut actors = Vec::new();
            if let Some(l) = riot_leader {
                actors.push(l);
            }
            if let Some(r) = target_ruler {
                actors.push(r);
            }
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Politics,
                false,
                format!("Bread Riot erupted in {} led by {}", tname, leader_str),
                format!(
                    "{} rallied restless crowds against {} at {}% unrest (drivers: {}).",
                    leader_str, ruler_str, unrest, driver_text
                ),
                Some(town_id),
                Some(tile),
                actors,
                None,
            );
        } else if in_riot && unrest <= 42 && !under_siege {
            world.towns[t_idx].in_riot = false;
        }
        let calm_pct = if has_legal_codes { 28 } else { 15 };
        if !under_siege && !tax_high && world.towns[t_idx].unrest > 0 && world.rng.chance_pct(calm_pct) {
            world.towns[t_idx].unrest = world.towns[t_idx].unrest.saturating_sub(1);
        }

        // Only run realm-level maintenance once per realm (when visiting its capital town)
        let Some(top_realm) = crate::titles::town_top_realm(world, town_id) else {
            continue;
        };
        if crate::titles::realm_capital_town(world, top_realm) != Some(town_id) {
            continue;
        }

        refresh_realm_council(world, top_realm);

        // Zero-Tyranny AI Traitor Title Revocation
        let sovereign_opt = world.title(top_realm).and_then(|t| t.holder);
        let Some(sovereign) = sovereign_opt else {
            continue;
        };
        if world.inhabited_person == Some(sovereign)
            || !world
                .person(sovereign)
                .is_some_and(|p| p.alive && p.age >= 16 && !crate::people::is_imprisoned(world, sovereign))
        {
            continue;
        }

        let vassals = crate::titles::realm_vassal_titles(world, top_realm);
        for vt in vassals {
            let Some(vh) = world.title(vt).and_then(|t| t.holder) else {
                continue;
            };
            let is_traitor = world
                .person(vh)
                .is_some_and(|p| p.alive && p.traitor_revocation_cause);
            if !is_traitor {
                continue;
            }
            if crate::titles::revoke_title(world, vt, sovereign).is_ok() {
                world.counters.ai_traitor_revocations =
                    world.counters.ai_traitor_revocations.saturating_add(1);
                // Immediately install a loyal replacement if over domain limit or to secure the fief
                let over_limit = crate::titles::domain_baronies(world, sovereign).len()
                    > crate::titles::domain_limit(world, sovereign);
                let is_higher = world
                    .title(vt)
                    .is_some_and(|t| t.tier > TitleTier::Barony);
                if over_limit || is_higher {
                    let pref_town = world.title(vt).and_then(|t| t.town_id.or(t.capital_town));
                    if let Some(loyal) =
                        crate::titles::pick_loyal_recipient(world, sovereign, top_realm, pref_town)
                    {
                        if crate::titles::grant_title(world, vt, loyal).is_ok() {
                            let year = world.clock.year;
                            if let Some(t) = world.title_mut(vt) {
                                t.fealty_sworn_year = Some(year);
                            }
                            if let Some(tid) = pref_town {
                                world.town_locks.stamp_fealty_lock(
                                    tid,
                                    top_realm,
                                    year,
                                    crate::types::TOWN_FEALTY_LOCK_YEARS,
                                );
                            }
                        }
                    }
                }
                break; // One revocation per bucket tick to keep transitions smooth
            }
        }
    }
}

// ============================================================================
// Seasonal Politics: 4 Unified Factions, Contracts, Border Wars & Non-State Actors
// ============================================================================

/// Seasonal faction power evaluation, ultimatum delivery, vassal border wars under `Low`
/// Crown Authority, feudal contracts, Guilds, Holy Orders, and Landless Camps.
pub fn step_season_politics(world: &mut SimWorld) {
    world.town_locks.prune_expired(world.clock.year);

    // Ensure every non-inhabited independent realm with pop >= 12 promptly staffs a Marshal & Council
    let need_council: Vec<TitleId> = world
        .titles
        .iter()
        .filter(|t| {
            t.dissolved_year.is_none()
                && t.de_facto_liege.is_none()
                && t.holder.is_some_and(|h| world.inhabited_person != Some(h))
                && t.council.marshal.is_none()
        })
        .map(|t| t.id)
        .collect();
    for rid in need_council {
        let pop_ok = crate::titles::realm_capital_town(world, rid)
            .and_then(|cid| world.town(cid))
            .is_some_and(|tw| tw.residents.len() >= 12);
        if pop_ok {
            refresh_realm_council(world, rid);
        }
    }

    step_power_blocs_and_regime_shifts(world);
    step_council_duties_and_stipends(world);
    step_government_priorities(world);
    sanitize_and_update_factions(world);
    step_senate_and_parliament_votes(world);
    step_vassal_border_wars(world);
    step_feudal_contracts(world);
    step_guilds(world);
    step_holy_orders(world);
    step_landless_camps(world);
    step_criminal_justice(world);
    crate::titles::reconcile_all_titles(world);
}

/// Real seasonal mechanics + conserved 3..=5g/season stipends for ALL 5 Council seats
/// (`Marshal`, `Steward`, `Chancellor`, `Spymaster`, `CourtChaplain`).
fn step_council_duties_and_stipends(world: &mut SimWorld) {
    let realms: Vec<(TitleId, TitleTier, Option<PersonId>, crate::types::CouncilSeats)> = world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none() && t.holder.is_some())
        .map(|t| (t.id, t.tier, t.holder, t.council.clone()))
        .collect();

    for (realm_id, tier, sovereign_opt, council) in realms {
        let Some(cap) = crate::titles::realm_capital_town(world, realm_id) else {
            continue;
        };
        if !world.town(cap).is_some_and(|t| t.alive) {
            continue;
        }
        let stipend: u32 = match tier {
            TitleTier::Barony => 3,
            TitleTier::Duchy => 4,
            TitleTier::Kingdom | TitleTier::Empire => 5,
        };

        for seat in CouncilSeat::ALL {
            let Some(cid) = council.get(seat) else {
                continue;
            };
            let Some((c_alive, c_skills, c_faith)) = world
                .person(cid)
                .filter(|p| p.alive && p.age >= 16 && !crate::people::is_imprisoned(world, cid))
                .map(|p| (p.alive, p.skills, p.faith_id))
            else {
                continue;
            };
            if !c_alive {
                continue;
            }

            // Conserved 3..=5g/season council stipend from capital treasury -> councillor wealth
            let can_pay = world
                .town(cap)
                .is_some_and(|tw| tw.treasury >= stipend.saturating_add(15));
            if can_pay {
                let paid = crate::economy::transfer_person_town_gold(world, cid, cap, stipend, false);
                if paid > 0 {
                    world.economy_ledger.total_wages_paid = world
                        .economy_ledger
                        .total_wages_paid
                        .saturating_add(paid as u64);
                }
            }

            match seat {
                CouncilSeat::Marshal => {
                    let skill = (c_skills.combat as u16 + c_skills.leadership as u16) / 2;
                    if let Some(tw) = world.town_mut(cap) {
                        if tw.under_siege.is_none() && tw.garrison_strength < 40 {
                            let gain = if skill >= 55 { 2 } else { 1 };
                            tw.garrison_strength = tw.garrison_strength.saturating_add(gain).min(45);
                        }
                        if skill >= 45 && tw.unrest > 0 {
                            tw.unrest = tw.unrest.saturating_sub(1);
                        }
                    }
                }
                CouncilSeat::Steward => {
                    let skill = (c_skills.trading as u16 + c_skills.farming as u16) / 2;
                    let dev_roll = skill >= 50 && world.rng.chance_pct(25);
                    if let Some(tw) = world.town_mut(cap) {
                        if dev_roll && tw.development < 95 {
                            tw.development = tw.development.saturating_add(1);
                        }
                        if skill >= 40 && tw.unpaid_garrison_seasons > 0 && tw.treasury >= 25 {
                            tw.unpaid_garrison_seasons = tw.unpaid_garrison_seasons.saturating_sub(1);
                        }
                    }
                }
                CouncilSeat::Chancellor => {
                    let skill = c_skills.diplomacy;
                    if skill >= 40 {
                        let leg_roll = world.rng.chance_pct(20);
                        if let Some(rt) = world.title_mut(realm_id) {
                            if rt.threat > 0 {
                                rt.threat = rt.threat.saturating_sub(if skill >= 65 { 2 } else { 1 });
                            }
                            if rt.legitimacy < 85 && leg_roll {
                                rt.legitimacy = rt.legitimacy.saturating_add(1).min(100);
                            }
                        }
                    }
                }
                CouncilSeat::Spymaster => {
                    let skill = c_skills.intrigue;
                    if let Some(sov) = sovereign_opt {
                        let detect_chance = (12 + (skill as u32 / 3)).min(50);
                        if world.rng.chance_pct(detect_chance) {
                            // Counter-espionage: expose an unexposed hostile secret targeting our realm/sovereign
                            let realm_towns = crate::titles::realm_towns(world, realm_id);
                            let sec_idx = world.secrets.iter().position(|s| {
                                !s.exposed
                                    && s.owner_id != sov
                                    && s.owner_id != cid
                                    && matches!(
                                        s.kind,
                                        crate::types::SecretKind::Murderer
                                            | crate::types::SecretKind::TreasonousConspirator
                                            | crate::types::SecretKind::Embezzler
                                    )
                                    && world
                                        .person(s.owner_id)
                                        .is_some_and(|p| p.alive && realm_towns.contains(&p.home_town))
                            });
                            if let Some(idx) = sec_idx {
                                world.secrets[idx].exposed = true;
                            }
                        }
                    }
                }
                CouncilSeat::CourtChaplain => {
                    let skill = c_skills.scholarship;
                    if let Some(fid) = c_faith {
                        if let Some(f) = world.faiths.get_mut(fid.index()) {
                            if f.fervor < 75 && skill >= 40 && world.rng.chance_pct(30) {
                                f.fervor = f.fervor.saturating_add(1).min(100);
                            }
                        }
                    }
                    if let Some(tw) = world.town_mut(cap) {
                        if tw.faith_id == c_faith && c_faith.is_some() && tw.unrest > 0 {
                            tw.unrest = tw.unrest.saturating_sub(if skill >= 55 { 2 } else { 1 });
                        }
                    }
                }
            }
        }
    }
}

/// Government-distinct AI priorities (`FeudalMonarchy`, `MaritimeRepublic`, `FreeCharteredCity`,
/// `Theocracy`, `HighlandClan`, `PeasantCommune`).
fn step_government_priorities(world: &mut SimWorld) {
    let realms: Vec<(TitleId, GovernmentForm, Option<PersonId>)> = world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none() && t.holder.is_some())
        .map(|t| (t.id, t.government, t.holder))
        .collect();

    for (realm_id, gov, holder_opt) in realms {
        if holder_opt.is_some_and(|h| world.inhabited_person == Some(h)) {
            continue;
        }
        let Some(cap) = crate::titles::realm_capital_town(world, realm_id) else {
            continue;
        };
        match gov {
            GovernmentForm::FeudalMonarchy => {
                // Prioritize martial readiness & balanced feudal authority
                if let Some(tw) = world.town_mut(cap) {
                    if tw.under_siege.is_none() && tw.garrison_strength < 22 && tw.treasury >= 40 {
                        tw.garrison_strength = tw.garrison_strength.saturating_add(1);
                    }
                }
            }
            GovernmentForm::MaritimeRepublic => {
                // Prioritize maritime trade & merchant fleets; avoid punitive high tariffs
                if let Some(rt) = world.title_mut(realm_id) {
                    if rt.tax_law == ObligationLevel::High {
                        rt.tax_law = ObligationLevel::Normal;
                    }
                }
                let cog_roll = world.rng.chance_pct(25);
                if let Some(tw) = world.town_mut(cap) {
                    if tw.has_ocean_access
                        && tw.dock_tier >= 1
                        && tw.shipyard_queue.is_empty()
                        && tw.treasury >= 90
                        && cog_roll
                    {
                        tw.shipyard_queue.push((crate::types::ShipKind::TradeCog, 2));
                    }
                }
            }
            GovernmentForm::SteppeKhanate => {
                if let Some(rt) = world.title_mut(realm_id) {
                    rt.herd_strength = rt.herd_strength.saturating_add(1).min(500);
                }
            }
            GovernmentForm::FreeCharteredCity => {
                // Prioritize guild harmony & civic development
                if let Some(rt) = world.title_mut(realm_id) {
                    if rt.tax_law == ObligationLevel::High {
                        rt.tax_law = ObligationLevel::Normal;
                    }
                }
                if let Some(tw) = world.town_mut(cap) {
                    if tw.guild_strike_active {
                        tw.guild_strike_active = false;
                        tw.unrest = tw.unrest.saturating_sub(5);
                    }
                }
            }
            GovernmentForm::Theocracy => {
                // Prioritize faith fervor & plague relief
                let faith_opt = world.town(cap).and_then(|t| t.faith_id);
                if let Some(fid) = faith_opt {
                    if let Some(f) = world.faiths.get_mut(fid.index()) {
                        if f.fervor < 85 {
                            f.fervor = f.fervor.saturating_add(1).min(100);
                        }
                    }
                }
                if let Some(tw) = world.town_mut(cap) {
                    if tw.plague_severity > 0 {
                        tw.plague_severity = tw.plague_severity.saturating_sub(4);
                    }
                }
            }
            GovernmentForm::HighlandClan => {
                // Prioritize clan solidarity & Tanistry cohesion
                if let Some(rt) = world.title_mut(realm_id) {
                    if rt.succession_law != crate::types::SuccessionLaw::Tanistry {
                        rt.succession_law = crate::types::SuccessionLaw::Tanistry;
                    }
                }
                if let Some(tw) = world.town_mut(cap) {
                    tw.unrest = tw.unrest.saturating_sub(2);
                }
            }
            GovernmentForm::PeasantCommune => {
                // Historically fragile: prioritize freeholder grain & dismantle estates,
                // but when treasury or food dip, suffer heightened reactionary instability!
                if let Some(rt) = world.title_mut(realm_id) {
                    if rt.tax_law == ObligationLevel::High {
                        rt.tax_law = ObligationLevel::Low;
                    }
                }
                let r_towns = crate::titles::realm_towns(world, realm_id);
                for rtid in r_towns {
                    let props = world
                        .town(rtid)
                        .map(|t| t.properties.clone())
                        .unwrap_or_default();
                    let mut broke_any = false;
                    for prid in props {
                        if let Some(pr) = world.properties.get_mut(prid.index()) {
                            if pr.is_noble_estate {
                                pr.is_noble_estate = false;
                                broke_any = true;
                            }
                        }
                    }
                    if let Some(tw) = world.town_mut(rtid) {
                        if broke_any {
                            tw.estate_share_bp = 0;
                        }
                        if tw.treasury < 35 || tw.granary_food < 20 {
                            // Fragility: fiscal/food strain fuels noble counter-revolution & unrest
                            tw.unrest = tw.unrest.saturating_add(5).min(100);
                            tw.power_blocs.nobility = tw.power_blocs.nobility.saturating_add(4).min(80);
                            tw.power_blocs.normalize();
                        } else {
                            tw.unrest = tw.unrest.saturating_sub(2);
                            if tw.granary_food < 120 {
                                tw.granary_food = tw.granary_food.saturating_add(4);
                            }
                        }
                    }
                }
            }
            GovernmentForm::TribalChiefdom => {}
        }

        // Wave 6 Statecraft Tech Hooks (`RoyalPostalRelays`, `EnlightenmentThought`, `PublicPamphlets`):
        let (has_postal, has_enlightenment, has_pamphlets) = world
            .town(cap)
            .map(|tw| {
                (
                    tw.known_techs.contains(&TechId::RoyalPostalRelays),
                    tw.known_techs.contains(&TechId::EnlightenmentThought),
                    tw.known_techs.contains(&TechId::PublicPamphlets),
                )
            })
            .unwrap_or((false, false, false));
        if has_postal {
            for rtid in crate::titles::realm_towns(world, realm_id) {
                if let Some(rtw) = world.town_mut(rtid) {
                    if rtw.control < 100 {
                        rtw.control = rtw.control.saturating_add(4).min(100);
                    }
                }
            }
        }
        if has_enlightenment {
            if let Some(rt) = world.title_mut(realm_id) {
                rt.religious_policy_zealous = false;
                if rt.legitimacy < 90 {
                    rt.legitimacy = rt.legitimacy.saturating_add(1).min(100);
                }
            }
        }
        if has_pamphlets {
            if let Some(tw) = world.town_mut(cap) {
                if tw.literacy_pct < 95 {
                    tw.literacy_pct = tw.literacy_pct.saturating_add(1).min(100);
                }
            }
        }
    }
}

/// Causally evolves each living town's 4 `PowerBlocs` (`nobility`, `burghers`, `clergy`, `folk`)
/// from buildings, guilds, temples, relics, walls, wars, and unrest, and triggers organic
/// mid-game Regime Shifts (`FeudalMonarchy` <-> `MaritimeRepublic` <-> `Theocracy` <-> `FreeCharteredCity`).
fn step_power_blocs_and_regime_shifts(world: &mut SimWorld) {
    let is_spring = world.clock.season == crate::types::Season::Spring;
    let year = world.clock.year;
    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();

    for tid in town_ids {
        let Some((
            wall_tier,
            dock_tier,
            trade_partners_len,
            relics_len,
            unrest,
            guild_strike,
            buildings,
            properties,
            has_faith,
            faith_opt,
            garrison_strength,
            granary_food,
            carrying_cap,
            trade_trips,
            estate_share_bp,
            in_revolt,
        )) = world.town(tid).map(|tw| {
            (
                tw.wall_tier,
                tw.dock_tier,
                tw.trade_partners.len(),
                tw.relics.len(),
                tw.unrest,
                tw.guild_strike_active,
                tw.buildings.clone(),
                tw.properties.clone(),
                tw.faith_id.is_some(),
                tw.faith_id,
                tw.garrison_strength,
                tw.granary_food,
                tw.carrying_capacity,
                tw.trade_trips_this_year.saturating_add(tw.trade_trips_last_year),
                tw.estate_share_bp,
                tw.in_revolt,
            )
        }) else {
            continue;
        };

        let top_realm = crate::titles::town_top_realm(world, tid);
        let at_war = top_realm.is_some_and(|r| world.active_wars.iter().any(|w| w.involves(r)));
        let is_holy_site = world.faiths.iter().any(|f| f.holy_site_town == Some(tid));
        let has_guild = world.guilds.iter().any(|g| g.chapters.contains(&tid));
        let guild_treasury_sum: u32 = world
            .guilds
            .iter()
            .filter(|g| g.chapters.contains(&tid))
            .map(|g| g.treasury)
            .sum();
        let faith_treasury: u32 = faith_opt
            .and_then(|fid| world.economy_ledger.faith_treasuries.get(&fid).copied())
            .unwrap_or(0);
        let has_order = world.orders.iter().any(|o| o.commandery_town == tid);

        let cur_top_gov = top_realm
            .and_then(|r| world.title(r))
            .map(|t| t.government);
        let top_tax_law = top_realm
            .and_then(|r| world.title(r))
            .map(|t| t.tax_law)
            .unwrap_or(ObligationLevel::Normal);
        let realm_towns_list = top_realm
            .map(|r| crate::titles::realm_towns(world, r))
            .unwrap_or_else(|| vec![tid]);
        let realm_town_count = realm_towns_list.len();
        let realm_vassal_count = top_realm
            .map(|r| crate::titles::realm_vassal_titles(world, r).len())
            .unwrap_or(0);
        let realm_coastal_towns = realm_towns_list
            .iter()
            .filter(|&&rtid| world.town(rtid).is_some_and(|t| t.has_ocean_access))
            .count();

        let mut noble_or_knight_cnt = 0i32;
        let mut burgher_cnt = 0i32;
        let mut burgher_wealth_sum = 0u32;
        let mut clergy_cnt = 0i32;
        let mut commoner_cnt = 0i32;
        if let Some(tw) = world.town(tid) {
            for &pid in &tw.residents {
                if let Some(p) = world.person(pid) {
                    if p.alive && p.age >= 16 {
                        if p.is_knight || matches!(p.role, SocialRole::LandedNoble { .. } | SocialRole::Ruler { .. }) {
                            noble_or_knight_cnt += 1;
                        } else if matches!(p.role, SocialRole::Burgher { .. }) {
                            burgher_cnt += 1;
                            burgher_wealth_sum = burgher_wealth_sum.saturating_add(p.wealth);
                        } else if matches!(p.role, SocialRole::Clergy { .. }) {
                            clergy_cnt += 1;
                        } else if matches!(p.role, SocialRole::Commoner { .. }) {
                            commoner_cnt += 1;
                        }
                    }
                }
            }
        }
        let trade_ships = world
            .ships
            .iter()
            .filter(|s| {
                s.active
                    && s.owner_town == Some(tid)
                    && matches!(
                        s.kind,
                        crate::types::ShipKind::TradeCog | crate::types::ShipKind::ExplorerCaravel
                    )
            })
            .count() as i32;
        let (highland_biome, steppe_biome) = world
            .town(tid)
            .map(|t| {
                let is_hl = |tk: crate::types::TerrainKind| {
                    matches!(
                        tk,
                        crate::types::TerrainKind::Hills
                            | crate::types::TerrainKind::MountainPass
                            | crate::types::TerrainKind::Tundra
                    )
                };
                let is_st = |tk: crate::types::TerrainKind| {
                    matches!(
                        tk,
                        crate::types::TerrainKind::Steppe | crate::types::TerrainKind::Savanna
                    )
                };
                let center_t = world.tile(t.center.0, t.center.1).terrain;
                let mut adj_hl = 0usize;
                let mut adj_st = 0usize;
                for dy in -2i32..=2 {
                    for dx in -2i32..=2 {
                        let nx = t.center.0 as i32 + dx;
                        let ny = t.center.1 as i32 + dy;
                        if world.in_bounds(nx, ny) {
                            let tk = world.tile(nx as u16, ny as u16).terrain;
                            if is_hl(tk) {
                                adj_hl += 1;
                            }
                            if is_st(tk) {
                                adj_st += 1;
                            }
                        }
                    }
                }
                (
                    is_hl(center_t) || adj_hl >= 10,
                    is_st(center_t) || adj_st >= 10,
                )
            })
            .unwrap_or((false, false));

        let realm_feudal_scale: i32 = match realm_town_count {
            0..=1 => 0,
            2 => 16,
            3..=4 => 30,
            _ => 46,
        };
        let mut nobility_w: i32 = 34
            + (wall_tier as i32) * 14
            + ((garrison_strength as i32) / 3).min(14)
            + if at_war { 12 } else { 0 }
            + realm_feudal_scale
            + (realm_vassal_count.min(5) as i32) * 10
            + noble_or_knight_cnt.min(6) * 7
            + if cur_top_gov == Some(GovernmentForm::FeudalMonarchy) { 18 } else { 0 };
        let inland_hinterland_drag: i32 =
            if realm_town_count >= 4 && realm_coastal_towns * 2 < realm_town_count {
                14
            } else {
                0
            };
        let mut burghers_w: i32 = (6
            + (dock_tier as i32) * 10
            + trade_ships.min(4) * 9
            + (trade_partners_len as i32).min(5) * 4
            + ((trade_trips as i32) / 2).min(10)
            + ((guild_treasury_sum as i32) / 30).min(14)
            + ((burgher_wealth_sum as i32) / 80).min(12)
            + burgher_cnt.min(10) * 4
            + if has_guild { 10 } else { 0 }
            + if matches!(
                cur_top_gov,
                Some(GovernmentForm::MaritimeRepublic | GovernmentForm::FreeCharteredCity)
            ) {
                10
            } else {
                0
            })
        .saturating_sub(inland_hinterland_drag)
        .max(4);
        let is_monastic = world
            .town(tid)
            .is_some_and(|t| t.founding_origin == crate::types::FoundingOrigin::MonasticShrine);
        let mut clergy_w: i32 = 4
            + clergy_cnt.min(6) * 6
            + (relics_len as i32).min(4) * 8
            + ((faith_treasury as i32) / 40).min(12)
            + if has_faith { 4 } else { 0 }
            + if is_monastic { 54 } else { 0 }
            + if is_holy_site { 44 } else { 0 }
            + if has_order { 24 } else { 0 }
            + if cur_top_gov == Some(GovernmentForm::Theocracy) { 12 } else { 0 };
        let food_security_bonus = if granary_food >= (carrying_cap as u32).max(20) {
            8
        } else if granary_food < 15 {
            10 // Hunger mobilizes folk unrest!
        } else {
            0
        };
        let mut folk_w: i32 = 8
            + (commoner_cnt.min(18) / 2)
            + food_security_bonus
            + (unrest as i32) / 3
            + if guild_strike { 16 } else { 0 }
            + if highland_biome { 24 } else { 0 }
            + if matches!(
                cur_top_gov,
                Some(
                    GovernmentForm::HighlandClan
                        | GovernmentForm::TribalChiefdom
                        | GovernmentForm::PeasantCommune
                )
            ) {
                14
            } else {
                0
            };

        let mut agrarian_folk_bonus = 0i32;
        let mut has_temple = false;
        for bid in buildings {
            if let Some(b) = world.buildings.get(bid.index()) {
                match b.kind {
                    crate::types::BuildingKind::Guardhouse => nobility_w += 14 + (b.tier as i32) * 2,
                    crate::types::BuildingKind::TownHall if b.tier >= 2 => nobility_w += 14,
                    crate::types::BuildingKind::Market => burghers_w += 10 + (b.tier as i32) * 2,
                    crate::types::BuildingKind::Dock => burghers_w += 6 + (b.tier as i32) * 2,
                    crate::types::BuildingKind::Smithy
                    | crate::types::BuildingKind::Weaver
                    | crate::types::BuildingKind::Kiln => burghers_w += 3,
                    crate::types::BuildingKind::Temple => {
                        has_temple = true;
                        clergy_w += 12 + (b.tier as i32) * 3;
                    }
                    crate::types::BuildingKind::Library => clergy_w += 8,
                    crate::types::BuildingKind::FarmPlot
                    | crate::types::BuildingKind::Pasture
                    | crate::types::BuildingKind::Tavern => {
                        agrarian_folk_bonus = (agrarian_folk_bonus + 2).min(14);
                    }
                    _ => {}
                }
            }
        }
        folk_w += agrarian_folk_bonus;
        let mut noble_estates = 0i32;
        let mut freeholder_props = 0i32;
        for &prid in &properties {
            if let Some(pr) = world.properties.get(prid.index()) {
                if pr.is_noble_estate {
                    noble_estates += 1;
                } else {
                    freeholder_props += 1;
                }
            }
        }
        nobility_w += noble_estates.min(6) * 9;
        folk_w += freeholder_props.min(10) * 2;

        // Cross-Estate Friction (land tax vs tariffs, Clergy condemning usury, Nobles resisting free tenant migration):
        let mut friction_note: Option<&'static str> = None;
        // 1. Land Tax vs. Tariffs friction
        if top_tax_law == ObligationLevel::High {
            if burghers_w > nobility_w {
                // High crown tariffs/taxes anger Burghers & fuel guild tension
                burghers_w = (burghers_w - 4).max(4);
                folk_w += 4;
                if let Some(tw) = world.town_mut(tid) {
                    tw.unrest = tw.unrest.saturating_add(2).min(100);
                }
                friction_note = Some("High crown tariffs angered burghers");
            } else if noble_estates >= 2 {
                // High land taxes strain agrarian estates and push Folk unrest
                folk_w += 5;
                if let Some(tw) = world.town_mut(tid) {
                    tw.unrest = tw.unrest.saturating_add(1).min(100);
                }
                friction_note = Some("Heavy land tax strained estates & folk");
            }
        }
        // 2. Clergy condemning heavy loan interest / usury (>20% interest)
        let has_usury_loan = world.loans.iter().any(|l| {
            !l.defaulted
                && (l.borrower_town == tid || l.creditor_town == Some(tid))
                && l.amount_due > l.principal.saturating_add(l.principal / 5)
        });
        if has_usury_loan && (has_temple || clergy_cnt >= 1) {
            clergy_w += 6;
            burghers_w = (burghers_w - 4).max(4);
            if let Some(fid) = faith_opt {
                if let Some(f) = world.faiths.get_mut(fid.index()) {
                    f.fervor = f.fervor.saturating_add(1).min(100);
                }
            }
            if let Some(tw) = world.town_mut(tid) {
                tw.unrest = tw.unrest.saturating_add(2).min(100);
            }
            friction_note = Some("Clergy condemned usurious loan interest");
        }
        // 3. Nobles resisting free tenant migration (high estate concentration breeds peasant resentment)
        if noble_estates >= 2 && (estate_share_bp >= 4500 || nobility_w >= 45) && commoner_cnt >= 6 {
            folk_w += 6;
            if let Some(tw) = world.town_mut(tid) {
                tw.unrest = tw.unrest.saturating_add(2).min(100);
            }
            friction_note = Some("Nobles resisted free tenant migration");
        }
        if friction_note.is_some() || unrest >= 40 {
            let _ = refresh_town_unrest_breakdown(world, tid, friction_note);
        }

        let total = (nobility_w + burghers_w + clergy_w + folk_w).max(1);
        let t_nob = ((nobility_w * 100) / total).clamp(5, 80) as u8;
        let t_bur = ((burghers_w * 100) / total).clamp(5, 80) as u8;
        let t_cle = ((clergy_w * 100) / total).clamp(5, 80) as u8;
        let t_flk = 100u8.saturating_sub(t_nob).saturating_sub(t_bur).saturating_sub(t_cle);

        let step_toward = |cur: u8, target: u8| -> u8 {
            if cur < target {
                cur.saturating_add((target - cur).div_ceil(2).max(1)).min(target)
            } else if cur > target {
                cur.saturating_sub((cur - target).div_ceil(2).max(1)).max(target)
            } else {
                cur
            }
        };

        let (blocs, dom_years) = if let Some(tw) = world.town_mut(tid) {
            tw.power_blocs.nobility = step_toward(tw.power_blocs.nobility, t_nob);
            tw.power_blocs.burghers = step_toward(tw.power_blocs.burghers, t_bur);
            tw.power_blocs.clergy = step_toward(tw.power_blocs.clergy, t_cle);
            tw.power_blocs.folk = step_toward(tw.power_blocs.folk, t_flk);
            tw.power_blocs.normalize();
            (tw.power_blocs, tw.bloc_dominance_years)
        } else {
            continue;
        };

        // Organic `WayOfLife` progression for ALL mature towns (so settled towns naturally
        // evolve past `FrontierFolk` by Year 25+ or once walls/docks/development mature!).
        let town_mature = world.town(tid).is_some_and(|tw| {
            year >= 20
                && tw.way_of_life == crate::types::WayOfLife::FrontierFolk
                && (year >= 25 || tw.development >= 20 || tw.wall_tier >= 1 || tw.dock_tier >= 1)
        });
        if town_mature {
            let new_wol = if cur_top_gov == Some(GovernmentForm::MaritimeRepublic)
                || (dock_tier >= 1 && (blocs.burghers >= 32 || trade_ships >= 1))
            {
                crate::types::WayOfLife::MaritimeMerchantRepublic
            } else if cur_top_gov == Some(GovernmentForm::FreeCharteredCity)
                || (has_guild && blocs.burghers >= 34)
            {
                crate::types::WayOfLife::FreeCharteredCity
            } else if cur_top_gov == Some(GovernmentForm::Theocracy)
                || (has_faith && (is_holy_site || is_monastic || blocs.clergy >= 34))
            {
                crate::types::WayOfLife::SacredCity
            } else if cur_top_gov == Some(GovernmentForm::HighlandClan)
                || (highland_biome && wall_tier < 2 && blocs.nobility < 40)
            {
                crate::types::WayOfLife::HighlandClan
            } else {
                crate::types::WayOfLife::FeudalKingdom
            };
            if let Some(tw) = world.town_mut(tid) {
                tw.way_of_life = new_wol;
                tw.way_of_life_adopted_year = Some(year);
            }
        }

        // Only evaluate regime shifts on independent realm capitals after year 15
        let Some(realm_id) = top_realm else {
            continue;
        };
        if year < 15 || crate::titles::realm_capital_town(world, realm_id) != Some(tid) {
            continue;
        }
        let Some((cur_gov, holder_opt, tier, is_indep)) = world
            .title(realm_id)
            .map(|t| (t.government, t.holder, t.tier, t.de_facto_liege.is_none()))
        else {
            continue;
        };
        if !is_indep || holder_opt.is_some_and(|h| world.inhabited_person == Some(h)) {
            continue;
        }

        // Determine dominant bloc and target GovernmentForm purely organically through local weights &
        // sustained civic mechanics (NO hardcoded quotas or ratios!).
        let max_bloc = blocs.nobility.max(blocs.burghers).max(blocs.clergy).max(blocs.folk);
        let feudal_flip_threshold = if matches!(
            cur_gov,
            GovernmentForm::TribalChiefdom
                | GovernmentForm::HighlandClan
                | GovernmentForm::PeasantCommune
        ) {
            34
        } else {
            40
        };
        let sustained_mercantile_coast =
            dock_tier >= 2 || (dock_tier >= 1 && trade_ships >= 1 && has_guild);
        let land_revolt_commune = (in_revolt || unrest >= 80)
            && (estate_share_bp >= 5000 || noble_estates >= 3)
            && blocs.folk >= 42;
        let target_gov = if blocs.folk >= 55 || land_revolt_commune {
            Some(GovernmentForm::PeasantCommune)
        } else if blocs.burghers >= 44
            && blocs.burghers >= blocs.nobility.saturating_add(6)
            && blocs.burghers >= blocs.clergy
        {
            if sustained_mercantile_coast {
                Some(GovernmentForm::MaritimeRepublic)
            } else if has_guild || blocs.burghers >= 48 {
                Some(GovernmentForm::FreeCharteredCity)
            } else {
                None
            }
        } else if has_faith
            && blocs.clergy >= 42
            && blocs.clergy >= blocs.nobility.saturating_add(4)
            && (is_holy_site || is_monastic || has_order || clergy_cnt >= 2)
        {
            Some(GovernmentForm::Theocracy)
        } else if steppe_biome
            && blocs.burghers < 30
            && blocs.clergy < 36
            && wall_tier < 2
            && cur_gov == GovernmentForm::TribalChiefdom
        {
            Some(GovernmentForm::SteppeKhanate)
        } else if highland_biome
            && blocs.burghers < 30
            && blocs.clergy < 36
            && blocs.folk >= 30
            && wall_tier < 2
            && realm_town_count <= 2
            && blocs.nobility < 40
            && cur_gov == GovernmentForm::TribalChiefdom
        {
            Some(GovernmentForm::HighlandClan)
        } else if blocs.nobility >= feudal_flip_threshold
            && blocs.nobility >= blocs.burghers.saturating_add(4)
            && blocs.nobility >= blocs.clergy
            && matches!(
                cur_gov,
                GovernmentForm::MaritimeRepublic
                    | GovernmentForm::FreeCharteredCity
                    | GovernmentForm::Theocracy
                    | GovernmentForm::TribalChiefdom
                    | GovernmentForm::HighlandClan
                    | GovernmentForm::SteppeKhanate
                    | GovernmentForm::PeasantCommune
            )
            && !is_monastic
            && !(cur_gov == GovernmentForm::HighlandClan && highland_biome && wall_tier == 0 && realm_town_count == 1)
            && !(cur_gov == GovernmentForm::SteppeKhanate && steppe_biome && wall_tier == 0 && realm_town_count <= 2)
        {
            Some(GovernmentForm::FeudalMonarchy)
        } else {
            None
        };

        let wants_shift = target_gov.is_some_and(|g| g != cur_gov);
        let mut updated_dom_years = dom_years;
        if is_spring {
            if let Some(tw) = world.town_mut(tid) {
                if wants_shift {
                    tw.bloc_dominance_years = tw.bloc_dominance_years.saturating_add(1);
                } else {
                    tw.bloc_dominance_years = tw.bloc_dominance_years.saturating_sub(1);
                }
                updated_dom_years = tw.bloc_dominance_years;
            }
        }

        let reform_score = holder_opt
            .map(|h| {
                crate::people::personality_decision_score(
                    world,
                    h,
                    None,
                    crate::people::DecisionKind::RegimeReform,
                )
            })
            .unwrap_or(0);

        if let Some(new_gov) = target_gov {
            let forced_contradiction = (max_bloc >= 65 && updated_dom_years >= 4)
                || (new_gov == GovernmentForm::PeasantCommune && land_revolt_commune);
            let organic_roll = updated_dom_years >= 2
                && world.rng.chance_pct(if reform_score >= 10 { 60 } else { 50 });
            if new_gov != cur_gov && (forced_contradiction || organic_roll) {
                let cap_base = world
                    .town(tid)
                    .map(|t| t.name.clone())
                    .unwrap_or_else(|| "Aldermere".to_string());
                let raw_name = crate::titles::format_title_name(tier, new_gov, &cap_base);
                let new_name = crate::titles::ensure_unique_realm_name(world, &raw_name, Some(realm_id));
                if let Some(rt) = world.title_mut(realm_id) {
                    rt.government = new_gov;
                    rt.name = new_name.clone();
                    rt.legitimacy = (rt.legitimacy + 10).min(100);
                    rt.last_law_change_year = year;
                    // Align constitutional succession law with the new regime!
                    rt.succession_law = match new_gov {
                        GovernmentForm::MaritimeRepublic
                        | GovernmentForm::FreeCharteredCity
                        | GovernmentForm::Theocracy
                        | GovernmentForm::PeasantCommune => crate::types::SuccessionLaw::FeudalElective,
                        GovernmentForm::HighlandClan | GovernmentForm::SteppeKhanate => {
                            crate::types::SuccessionLaw::Tanistry
                        }
                        GovernmentForm::FeudalMonarchy | GovernmentForm::TribalChiefdom => {
                            crate::types::SuccessionLaw::Primogeniture
                        }
                    };
                }
                if new_gov == GovernmentForm::PeasantCommune {
                    // Break noble estates back to freeholders, drop unrest, boost grain!
                    for rtid in crate::titles::realm_towns(world, realm_id) {
                        let rprops = world
                            .town(rtid)
                            .map(|t| t.properties.clone())
                            .unwrap_or_default();
                        for prid in rprops {
                            if let Some(pr) = world.properties.get_mut(prid.index()) {
                                pr.is_noble_estate = false;
                            }
                        }
                        if let Some(rtw) = world.town_mut(rtid) {
                            rtw.estate_share_bp = 0;
                            rtw.in_revolt = false;
                            rtw.in_riot = false;
                            rtw.unrest = rtw.unrest.saturating_sub(25);
                            rtw.granary_food = rtw.granary_food.saturating_add(30);
                        }
                    }
                    // Elect a Commoner Tribune if current ruler is not player-inhabited
                    if let Some(tribune) = crate::titles::choose_heir(world, realm_id, None) {
                        if world.inhabited_person != holder_opt {
                            let _ = crate::titles::grant_title(world, realm_id, tribune);
                        }
                    }
                    // Neighboring FeudalMonarchy kings incur -25 opinion toward the Peasant Commune Tribune!
                    let tribune_id = world.title(realm_id).and_then(|t| t.holder);
                    if let Some(trib) = tribune_id {
                        let feudal_kings: Vec<PersonId> = world
                            .titles
                            .iter()
                            .filter(|t| {
                                t.dissolved_year.is_none()
                                    && t.de_facto_liege.is_none()
                                    && t.id != realm_id
                                    && t.government == GovernmentForm::FeudalMonarchy
                                    && t.tier >= TitleTier::Duchy
                            })
                            .filter_map(|t| t.holder)
                            .filter(|&kh| kh != trib && world.person(kh).is_some_and(|p| p.alive))
                            .collect();
                        for kh in feudal_kings {
                            crate::people::add_opinion_modifier(
                                world,
                                kh,
                                trib,
                                "Fears Peasant Commune".to_string(),
                                -25,
                                Some(25),
                            );
                        }
                    }
                }
                if let Some(tw) = world.town_mut(tid) {
                    tw.bloc_dominance_years = 0;
                    tw.unrest = tw.unrest.saturating_sub(15);
                    if year >= 20 {
                        tw.way_of_life = match new_gov {
                            GovernmentForm::FeudalMonarchy => crate::types::WayOfLife::FeudalKingdom,
                            GovernmentForm::MaritimeRepublic => {
                                crate::types::WayOfLife::MaritimeMerchantRepublic
                            }
                            GovernmentForm::FreeCharteredCity => {
                                crate::types::WayOfLife::FreeCharteredCity
                            }
                            GovernmentForm::Theocracy => crate::types::WayOfLife::SacredCity,
                            GovernmentForm::HighlandClan | GovernmentForm::SteppeKhanate => {
                                crate::types::WayOfLife::HighlandClan
                            }
                            GovernmentForm::TribalChiefdom | GovernmentForm::PeasantCommune => {
                                crate::types::WayOfLife::FrontierFolk
                            }
                        };
                        tw.way_of_life_adopted_year = Some(year);
                    }
                }
                world.counters.mid_game_regime_shifts =
                    world.counters.mid_game_regime_shifts.saturating_add(1);
                world.counters.personality_macro_events =
                    world.counters.personality_macro_events.saturating_add(1);
                let tile = world.town(tid).map(|t| t.center);
                let tname = world.town(tid).map(|t| t.name.clone()).unwrap_or_default();
                let gov_label = match new_gov {
                    GovernmentForm::FeudalMonarchy => "Feudal Monarchy",
                    GovernmentForm::MaritimeRepublic => "Maritime Republic",
                    GovernmentForm::Theocracy => "Theocracy",
                    GovernmentForm::FreeCharteredCity => "Free Chartered City",
                    GovernmentForm::HighlandClan => "Highland Clan",
                    GovernmentForm::TribalChiefdom => "Tribal Chiefdom",
                    GovernmentForm::PeasantCommune => "Peasant Commune",
                    GovernmentForm::SteppeKhanate => "Steppe Khanate",
                };
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Politics,
                    true,
                    format!("{} shifted regime to {} in {}", new_name, gov_label, tname),
                    format!(
                        "Sustained dominance of the local power bloc (Nobility {}%, Burghers {}%, Clergy {}%, Folk {}%) reshaped the realm's constitution.",
                        blocs.nobility, blocs.burghers, blocs.clergy, blocs.folk
                    ),
                    Some(tid),
                    tile,
                    holder_opt.into_iter().collect(),
                    None,
                );
            }
        }
    }
}

/// Evaluates all 4 unified faction types strictly enforcing:
/// - At most 1 active faction per vassal (`multi_faction_members == 0`),
/// - Zero Crown Domain titles in any faction (`crown_domain_in_faction == 0`),
/// - Zero imprisoned/child/dead leaders or members (`prisoner_started_faction_or_war == 0`),
/// - Full `TownLockLedger` compliance (`illegal_town_independence == 0`).
fn sanitize_and_update_factions(world: &mut SimWorld) {
    let year = world.clock.year;
    let mut claimed_titles: BTreeSet<TitleId> = BTreeSet::new();

    // 1. Sanitize existing active factions
    for f_idx in 0..world.factions.len() {
        if !world.factions[f_idx].active {
            continue;
        }
        let target_realm = world.factions[f_idx].target_realm;
        let kind = world.factions[f_idx].kind;
        let target_ok = world.title(target_realm).is_some_and(|t| {
            t.dissolved_year.is_none() && t.de_facto_liege.is_none() && t.holder.is_some()
        });
        if !target_ok {
            world.factions[f_idx].active = false;
            world.factions[f_idx].member_titles.clear();
            continue;
        }
        if kind == FactionKind::Claimant {
            let claimant_ok = world.factions[f_idx]
                .claimant_id
                .is_some_and(|cid| {
                    world.person(cid).is_some_and(|p| {
                        p.alive
                            && p.age >= 16
                            && !p.traitor_revocation_cause
                            && !crate::people::is_imprisoned(world, cid)
                    })
                });
            if !claimant_ok {
                world.factions[f_idx].active = false;
                world.factions[f_idx].member_titles.clear();
                continue;
            }
        }
        if kind == FactionKind::RegencyCoup {
            let has_regent = world
                .title(target_realm)
                .is_some_and(|t| t.regent.is_some());
            if !has_regent {
                world.factions[f_idx].active = false;
                world.factions[f_idx].member_titles.clear();
                continue;
            }
        }

        let target_holder = world.title(target_realm).and_then(|t| t.holder);
        let old_members: Vec<TitleId> = world.factions[f_idx]
            .member_titles
            .iter()
            .copied()
            .collect();
        let mut valid_members = BTreeSet::new();
        for mt in old_members {
            if !is_vassal_eligible_for_faction(world, mt, target_realm, target_holder, kind, year) {
                continue;
            }
            // Global 1-faction-per-vassal lock
            if claimed_titles.insert(mt) {
                valid_members.insert(mt);
            }
        }

        world.factions[f_idx].member_titles = valid_members;
        if world.factions[f_idx].member_titles.is_empty() {
            world.factions[f_idx].active = false;
            continue;
        }

        // Ensure leader is alive, free, adult, and holds a member title
        let cur_leader = world.factions[f_idx].leader_id;
        let leader_valid = world.person(cur_leader).is_some_and(|p| {
            p.alive && p.age >= 16 && !crate::people::is_imprisoned(world, cur_leader)
        }) && world.factions[f_idx]
            .member_titles
            .iter()
            .any(|&mt| world.title(mt).and_then(|t| t.holder) == Some(cur_leader));
        if !leader_valid {
            if let Some(new_l) = world.factions[f_idx]
                .member_titles
                .iter()
                .find_map(|&mt| world.title(mt).and_then(|t| t.holder))
            {
                world.factions[f_idx].leader_id = new_l;
            } else {
                world.factions[f_idx].active = false;
            }
        }
    }

    // 2. Evaluate unaffiliated vassals to join or form unified factions
    let ind_realms: Vec<TitleId> = world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none() && t.holder.is_some())
        .map(|t| t.id)
        .collect();

    for realm_id in ind_realms {
        let target_holder = world.title(realm_id).and_then(|t| t.holder);
        let Some(liege_pid) = target_holder else {
            continue;
        };
        let realm_auth = world
            .title(realm_id)
            .map(|t| t.crown_authority)
            .unwrap_or(AuthorityLevel::Medium);
        let realm_tax = world
            .title(realm_id)
            .map(|t| t.tax_law)
            .unwrap_or(ObligationLevel::Normal);
        let has_entrenched_regent = world
            .title(realm_id)
            .and_then(|t| t.regent.as_ref())
            .is_some_and(|r| r.entrenchment >= 55);

        let vassals = crate::titles::realm_vassal_titles(world, realm_id);
        for vt in vassals {
            if claimed_titles.contains(&vt) {
                continue;
            }
            let Some(vh) = world.title(vt).and_then(|t| t.holder) else {
                continue;
            };
            if world.inhabited_person == Some(vh) {
                continue;
            }
            let desire = crate::titles::independence_desire(world, vt);
            let opinion = crate::people::compute_opinion_breakdown(world, vh, liege_pid).total;
            let revolt_score = crate::people::personality_decision_score(
                world,
                vh,
                Some(liege_pid),
                crate::people::DecisionKind::Revolt,
            );
            // Syncretic / tolerant multi-faith empires suffer far less religious separatism (`E-6`)!
            let syncretic_calm: i16 = match (
                world.person(vh).and_then(|p| p.faith_id),
                world.person(liege_pid).and_then(|p| p.faith_id),
            ) {
                (Some(vf), Some(lf)) if vf != lf => {
                    let is_sync = world.faith(lf).is_some_and(|f| {
                        f.syncretic_with.contains(&vf)
                            || f.doctrines.contains(&Doctrine::TolerantSyncretism)
                    }) || world
                        .faith(vf)
                        .is_some_and(|f| f.syncretic_with.contains(&lf));
                    if is_sync { -16 } else { 0 }
                }
                _ => 0,
            };
            let feudal_oath_calm: i16 = if world
                .title(realm_id)
                .is_some_and(|t| t.government == GovernmentForm::FeudalMonarchy)
            {
                -6
            } else {
                0
            };
            let empire_crisis_surge: i16 = world
                .title(realm_id)
                .map(|t| {
                    let mut s = 0i16;
                    if t.tier == crate::types::TitleTier::Empire {
                        if t.administrative_decadence >= 55 {
                            s += ((t.administrative_decadence - 50) as i16) / 2;
                        }
                        if t.legitimacy <= 35 {
                            s += (40 - t.legitimacy as i16) / 2;
                        }
                        if t.legitimacy >= 65 && t.administrative_decadence <= 30 {
                            s -= 20;
                        }
                    }
                    s
                })
                .unwrap_or(0);
            let adj_desire = desire + revolt_score / 4 + syncretic_calm + feudal_oath_calm + empire_crisis_surge;

            // FIRST: Actively join a compatible EXISTING active faction targeting `realm_id`
            // so real multi-member coalitions (`member_titles.len() >= 2`) form organically!
            let compatible_existing_idx: Option<usize> = world
                .factions
                .iter()
                .enumerate()
                .filter(|(_, f)| f.active && f.target_realm == realm_id)
                .find_map(|(idx, f)| {
                    if !is_vassal_eligible_for_faction(
                        world,
                        vt,
                        realm_id,
                        target_holder,
                        f.kind,
                        year,
                    ) {
                        return None;
                    }
                    let sympathetic = match f.kind {
                        FactionKind::Independence => adj_desire >= 30 || opinion <= 0,
                        FactionKind::Claimant => {
                            let likes_claimant = f.claimant_id.is_some_and(|cid| {
                                let cop = crate::people::compute_opinion_breakdown(world, vh, cid).total;
                                cop >= opinion.saturating_sub(5)
                            });
                            (opinion <= 5 || revolt_score >= 10) && likes_claimant
                        }
                        FactionKind::LibertyCharter => {
                            (realm_auth >= AuthorityLevel::Medium || realm_tax == ObligationLevel::High)
                                && (opinion <= 18 || revolt_score >= 6)
                        }
                        FactionKind::RegencyCoup => {
                            has_entrenched_regent && (opinion <= 20 || revolt_score >= 8)
                        }
                    };
                    if sympathetic { Some(idx) } else { None }
                });

            if let Some(join_idx) = compatible_existing_idx {
                world.factions[join_idx].member_titles.insert(vt);
                claimed_titles.insert(vt);
                continue;
            }

            let chosen_kind_and_claimant: Option<(FactionKind, Option<PersonId>)> =
                if has_entrenched_regent
                    && (opinion < 15 || revolt_score >= 15)
                    && is_vassal_eligible_for_faction(
                        world,
                        vt,
                        realm_id,
                        target_holder,
                        FactionKind::RegencyCoup,
                        year,
                    )
                {
                    Some((FactionKind::RegencyCoup, None))
                } else if adj_desire >= 44
                    && is_vassal_eligible_for_faction(
                        world,
                        vt,
                        realm_id,
                        target_holder,
                        FactionKind::Independence,
                        year,
                    )
                {
                    Some((FactionKind::Independence, None))
                } else if (opinion <= -12 || revolt_score >= 20)
                    && is_vassal_eligible_for_faction(
                        world,
                        vt,
                        realm_id,
                        target_holder,
                        FactionKind::Claimant,
                        year,
                    )
                {
                    find_valid_claimant(world, realm_id, liege_pid, &[vh])
                        .map(|cid| (FactionKind::Claimant, Some(cid)))
                } else if (realm_auth == AuthorityLevel::High || realm_tax == ObligationLevel::High)
                    && (opinion <= 10 || revolt_score >= 10)
                    && is_vassal_eligible_for_faction(
                        world,
                        vt,
                        realm_id,
                        target_holder,
                        FactionKind::LibertyCharter,
                        year,
                    )
                {
                    Some((FactionKind::LibertyCharter, None))
                } else {
                    None
                };

            if let Some((kind, claimant_id)) = chosen_kind_and_claimant {
                // Join existing unified faction for `(realm_id, kind)` if one exists!
                if let Some(existing) = world
                    .factions
                    .iter_mut()
                    .find(|f| f.active && f.target_realm == realm_id && f.kind == kind)
                {
                    existing.member_titles.insert(vt);
                    claimed_titles.insert(vt);
                } else {
                    let fid = FactionId(world.factions.len() as u32);
                    let r_name = world
                        .title(realm_id)
                        .map(|t| t.name.clone())
                        .unwrap_or_else(|| "the Realm".to_string());
                    let mut members = BTreeSet::new();
                    members.insert(vt);
                    world.factions.push(Faction {
                        id: fid,
                        name: format!("{} of {}", kind.label(), r_name),
                        target_realm: realm_id,
                        kind,
                        leader_id: vh,
                        claimant_id,
                        member_titles: members,
                        discontent: 20,
                        power_pct_of_crown: 0,
                        created_year: year,
                        active: true,
                    });
                    claimed_titles.insert(vt);
                    if let Some(ftown) = crate::titles::realm_capital_town(world, vt) {
                        if let Some(tw) = world.town(ftown) {
                            let color = world.title(realm_id).map(|t| t.color_idx).unwrap_or(3);
                            world.push_visual_scene(VisualScene {
                                kind: VisualSceneKind::TavernFaction,
                                tile: tw.center,
                                secondary_tile: None,
                                realm_color: color,
                                participants: vec![vh],
                                ttl_subticks: 16,
                                label: format!("{} plotting in {}", kind.label(), tw.name),
                            });
                        }
                    }
                }
            }
        }
    }

    // 3. Recompute faction power & deliver ultimatums
    let fac_count = world.factions.len();
    for f_idx in 0..fac_count {
        if !world.factions[f_idx].active {
            continue;
        }
        let target_realm = world.factions[f_idx].target_realm;
        let kind = world.factions[f_idx].kind;
        let members: Vec<TitleId> = world.factions[f_idx]
            .member_titles
            .iter()
            .copied()
            .collect();
        let claimant_id = world.factions[f_idx].claimant_id;
        let leader_id = world.factions[f_idx].leader_id;

        let fac_towns: BTreeSet<TownId> = members
            .iter()
            .flat_map(|&mt| crate::titles::subordinate_towns(world, mt))
            .collect();
        let fac_power: u32 = fac_towns
            .iter()
            .filter_map(|&tid| world.town(tid))
            .map(|tw| tw.garrison_strength as u32 + 12)
            .sum();

        let all_realm_towns = crate::titles::realm_towns(world, target_realm);
        let crown_power: u32 = all_realm_towns
            .iter()
            .filter(|tid| !fac_towns.contains(tid))
            .filter_map(|&tid| world.town(tid))
            .map(|tw| tw.garrison_strength as u32 + 15)
            .sum::<u32>()
            .max(15);

        let pct = ((fac_power * 100) / crown_power).min(500) as u16;
        world.factions[f_idx].power_pct_of_crown = pct;
        if pct >= 65 {
            let gain = if pct >= 100 { 24 } else { 14 };
            world.factions[f_idx].discontent =
                world.factions[f_idx].discontent.saturating_add(gain).min(100);
        } else {
            world.factions[f_idx].discontent = world.factions[f_idx].discontent.saturating_sub(8);
        }

        // Ultimatum fires when discontent >= 85 and faction has real strength
        // (solo factions wait at least 1 year so fellow vassals can rally into multi-member coalitions)
        let coalition_ready = members.len() >= 2 || year > world.factions[f_idx].created_year;
        if world.factions[f_idx].discontent >= 85 && pct >= 70 && coalition_ready {
            let Some(&lead_title) = members.first() else {
                continue;
            };
            let liege_pid = world.title(target_realm).and_then(|t| t.holder);

            // Clean RegencyCoup palace resolution when faction is overwhelming: oust entrenched regent!
            if kind == FactionKind::RegencyCoup && pct >= 105 {
                let old_regent_info = world
                    .title(target_realm)
                    .and_then(|t| t.regent.as_ref())
                    .map(|r| (r.regent_id, r.entrenchment));
                if let Some(rt) = world.title_mut(target_realm) {
                    if rt.regent.is_some() {
                        rt.regent = Some(crate::types::RegencyState {
                            regent_id: leader_id,
                            entrenchment: 10,
                            embezzled_gold: 0,
                        });
                    }
                }
                world.factions[f_idx].active = false;
                world.counters.regency_events_or_coups =
                    world.counters.regency_events_or_coups.saturating_add(1);
                world.counters.personality_macro_events =
                    world.counters.personality_macro_events.saturating_add(1);
                let r_name = world
                    .title(target_realm)
                    .map(|t| t.name.clone())
                    .unwrap_or_default();
                let cap = crate::titles::realm_capital_town(world, target_realm);
                let tile = cap.and_then(|tid| world.town(tid).map(|t| t.center));
                let leader_name = world.full_name(leader_id);
                let old_regent_name = old_regent_info
                    .map(|(rid, _)| world.full_name(rid))
                    .unwrap_or_else(|| "the entrenched regent".to_string());
                let old_entrench = old_regent_info.map(|(_, e)| e).unwrap_or(55);
                let monarch_name = liege_pid
                    .map(|id| world.full_name(id))
                    .unwrap_or_else(|| "the young sovereign".to_string());
                if let Some(cap_tid) = cap {
                    let note = format!(
                        "Palace Coup: {} ousted regent {} ({}% entrenchment)",
                        leader_name, old_regent_name, old_entrench
                    );
                    let _ = refresh_town_unrest_breakdown(world, cap_tid, Some(&note));
                }
                let mut coup_actors = vec![leader_id];
                if let Some((orid, _)) = old_regent_info {
                    coup_actors.push(orid);
                }
                if let Some(lp) = liege_pid {
                    coup_actors.push(lp);
                }
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Politics,
                    true,
                    format!(
                        "Palace Coup: {} ousted regent {} in {}",
                        leader_name, old_regent_name, r_name
                    ),
                    format!(
                        "Backed by {} ({}% crown strength), {} toppled {} (entrenchment {}%) over governance of {}.",
                        text::plural(members.len(), "vassal", "vassals"),
                        pct,
                        leader_name,
                        old_regent_name,
                        old_entrench,
                        monarch_name
                    ),
                    cap,
                    tile,
                    coup_actors,
                    None,
                );
                continue;
            }

            // Peaceful concession path for LibertyCharter against Cautious/merciful/overmatched liege
            let liege_cautious = liege_pid.is_some_and(|lp| {
                let mercy = crate::people::personality_decision_score(
                    world,
                    lp,
                    Some(leader_id),
                    crate::people::DecisionKind::Mercy,
                );
                mercy >= 12
                    || world
                        .person(lp)
                        .is_some_and(|p| p.mind.brave_vs_cautious < -15 || p.traits.contains(&Trait::Cautious))
            });
            if kind == FactionKind::LibertyCharter && pct >= 105 && liege_cautious {
                if let Some(rt) = world.title_mut(target_realm) {
                    rt.crown_authority = match rt.crown_authority {
                        AuthorityLevel::High => AuthorityLevel::Medium,
                        _ => AuthorityLevel::Low,
                    };
                    rt.tax_law = ObligationLevel::Low;
                }
                for &mt in &members {
                    if let Some(t) = world.title_mut(mt) {
                        if let Some(ref mut c) = t.vassal_contract {
                            if c.rights.len() < 2 {
                                c.rights.insert(SpecialRight::CoinageTradeRights);
                            }
                        }
                    }
                }
                world.factions[f_idx].active = false;
                world.counters.liberty_faction_demands =
                    world.counters.liberty_faction_demands.saturating_add(1);
                world.counters.personality_macro_events =
                    world.counters.personality_macro_events.saturating_add(1);
                let r_name = world
                    .title(target_realm)
                    .map(|t| t.name.clone())
                    .unwrap_or_default();
                let cap = crate::titles::realm_capital_town(world, target_realm);
                let tile = cap.and_then(|tid| world.town(tid).map(|t| t.center));
                let member_names: Vec<String> = members
                    .iter()
                    .take(4)
                    .filter_map(|&mt| world.title(mt).map(|t| t.name.clone()))
                    .collect();
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Politics,
                    true,
                    format!(
                        "Crown conceded Liberty Charter in {} (backed by {})",
                        r_name,
                        member_names.join(", ")
                    ),
                    format!(
                        "{} yielded to {} to avert civil war.",
                        liege_pid
                            .map(|id| world.full_name(id))
                            .unwrap_or_else(|| "The Crown".to_string()),
                        text::plural(members.len(), "vassal", "vassals")
                    ),
                    cap,
                    tile,
                    vec![leader_id],
                    None,
                );
                continue;
            }

            let war_type = match kind {
                FactionKind::Independence => WarType::Independence,
                FactionKind::Claimant => WarType::Claimant,
                FactionKind::LibertyCharter => WarType::LibertyCharter,
                FactionKind::RegencyCoup => WarType::RegencyCoup,
            };

            // Double-check TownLockLedger & war gate right before declaring civil war
            let locked_out = kind == FactionKind::Independence
                && fac_towns.iter().any(|&tid| {
                    world
                        .town_locks
                        .can_town_secede_or_rebel(tid, target_realm, year, false)
                        .is_err()
                });
            if locked_out {
                world.factions[f_idx].active = false;
                continue;
            }

            let target_town = crate::titles::realm_capital_town(world, target_realm);
            if crate::war::can_start_or_join_war(world, lead_title, target_realm, war_type).is_ok()
            {
                if let Ok(war_id) = crate::war::declare_war(
                    world,
                    lead_title,
                    target_realm,
                    war_type,
                    target_town,
                    claimant_id,
                ) {
                    // Attach ALL co-conspirator faction vassals into this single Unified Civil War!
                    if let Some(war) = world.active_wars.iter_mut().find(|w| w.id == war_id) {
                        for &mt in &members {
                            if !war.attackers.contains(&mt) {
                                war.attackers.push(mt);
                                if let Some(mname) = world.titles.get(mt.index()).map(|t| t.name.clone()) {
                                    war.attacker_names_snapshot.push(mname);
                                }
                            }
                        }
                    }
                    world.factions[f_idx].active = false;
                    match kind {
                        FactionKind::Claimant => {
                            world.counters.claimant_wars_fought =
                                world.counters.claimant_wars_fought.saturating_add(1);
                        }
                        FactionKind::LibertyCharter => {
                            world.counters.liberty_faction_demands =
                                world.counters.liberty_faction_demands.saturating_add(1);
                        }
                        FactionKind::RegencyCoup => {
                            world.counters.regency_events_or_coups =
                                world.counters.regency_events_or_coups.saturating_add(1);
                        }
                        FactionKind::Independence => {}
                    }
                    world.counters.personality_macro_events =
                        world.counters.personality_macro_events.saturating_add(1);
                }
            }
        }
    }
}

/// Checks ALL structural invariants for a vassal title joining or staying in a faction.
fn is_vassal_eligible_for_faction(
    world: &SimWorld,
    vassal_title: TitleId,
    target_realm: TitleId,
    target_holder: Option<PersonId>,
    kind: FactionKind,
    year: u32,
) -> bool {
    let Some(t) = world.title(vassal_title) else {
        return false;
    };
    if t.dissolved_year.is_some()
        || vassal_title == target_realm
        || crate::titles::top_liege(world, vassal_title) != target_realm
    {
        return false;
    }
    // Crown Domain NEVER joins a faction!
    if t.holder.is_none() || t.holder == target_holder {
        return false;
    }
    if let Some(town_id) = t.town_id {
        if crate::titles::is_crown_domain(world, town_id) {
            return false;
        }
    }
    let holder_id = t.holder.unwrap();
    // Dead, child, or imprisoned vassals NEVER join a faction!
    if !world.person(holder_id).is_some_and(|p| {
        p.alive && p.age >= 16 && !crate::people::is_imprisoned(world, holder_id)
    }) {
        return false;
    }
    // Crushed rebellion lockdown & active truce blocks ALL factions
    if t.crushed_rebellion_until_year.is_some_and(|u| year < u) {
        return false;
    }
    if crate::war::have_active_truce(world, vassal_title, target_realm)
        || crate::war::are_realms_at_war(world, vassal_title, target_realm)
    {
        return false;
    }
    // Voluntary fealty 5-year peace guarantee + TownLockLedger enforcement!
    if t.fealty_sworn_year
        .is_some_and(|fy| year < fy.saturating_add(5))
    {
        return false;
    }
    let sub_towns = crate::titles::subordinate_towns(world, vassal_title);
    if sub_towns.is_empty() {
        return false;
    }
    if kind == FactionKind::Independence {
        for &tid in &sub_towns {
            if world
                .town_locks
                .can_town_secede_or_rebel(tid, target_realm, year, false)
                .is_err()
            {
                return false;
            }
        }
    } else {
        for &tid in &sub_towns {
            if world.town_locks.is_rebellion_crushed(tid, year) {
                return false;
            }
        }
    }
    true
}

/// Picks the best living adult Claimant by faction-member opinion + legitimacy (not first-in-list!).
fn find_valid_claimant(
    world: &SimWorld,
    realm_id: TitleId,
    current_holder: PersonId,
    voters: &[PersonId],
) -> Option<PersonId> {
    let holder_house = world.person(current_holder).map(|p| p.house_id);
    let candidates: Vec<(PersonId, bool, bool)> = world
        .people
        .iter()
        .filter_map(|p| {
            if !p.alive
                || p.age < 16
                || p.id == current_holder
                || p.traitor_revocation_cause
                || crate::people::is_imprisoned(world, p.id)
            {
                return None;
            }
            let claim_opt = p.claims.iter().find(|c| c.title_id == realm_id);
            let is_house_kin = holder_house == Some(p.house_id)
                && (p.mind.ambitious_vs_content > 5 || p.traits.contains(&Trait::Ambitious));
            if let Some(cl) = claim_opt {
                Some((p.id, true, cl.strong))
            } else if is_house_kin {
                Some((p.id, false, false))
            } else {
                None
            }
        })
        .collect();

    candidates
        .into_iter()
        .max_by_key(|&(cid, has_claim, strong_claim)| {
            let p = world.person(cid).unwrap();
            let avg_opinion: i32 = if voters.is_empty() {
                0
            } else {
                let sum: i32 = voters
                    .iter()
                    .map(|&v| crate::people::compute_opinion_breakdown(world, v, cid).total as i32)
                    .sum();
                sum / voters.len() as i32
            };
            let legitimacy_score: i32 = (if has_claim { 25 } else { 0 })
                + (if strong_claim { 25 } else { 0 })
                + (if !p.is_bastard { 15 } else { -15 })
                + (p.prestige / 12)
                + (p.skills.diplomacy as i32) / 2
                + (p.skills.leadership as i32) / 2;
            (avg_opinion * 2 + legitimacy_score, std::cmp::Reverse(cid.0))
        })
        .map(|(cid, _, _)| cid)
}

/// Conducts real individual Senate / Parliament / People's Assembly votes in Republics, Free Cities,
/// Peasant Communes, and Era V-VI `Parliamentarism` / `Constitutionalism` crowns with 4 real bills
/// (`War Levy`, `Civic Works Charter`, `Tax Reform`, `Offensive War Approval`) and constitutional veto friction.
fn step_senate_and_parliament_votes(world: &mut SimWorld) {
    let town_ids: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive)
        .map(|t| t.id)
        .collect();

    for tid in town_ids {
        let Some(top_realm) = crate::titles::town_top_realm(world, tid) else {
            continue;
        };
        if crate::titles::realm_capital_town(world, top_realm) != Some(tid) {
            continue;
        }
        let (gov, tax_law, levy_law, auth, threat, ruler_opt) = match world.title(top_realm) {
            Some(t) => (
                t.government,
                t.tax_law,
                t.levy_law,
                t.crown_authority,
                t.threat,
                t.holder,
            ),
            None => continue,
        };
        let (tname, has_parl, has_const, tile, residents, treasury) = match world.town(tid) {
            Some(tw) => (
                tw.name.clone(),
                tw.known_techs.contains(&TechId::Parliamentarism),
                tw.known_techs.contains(&TechId::Constitutionalism),
                tw.center,
                tw.residents.clone(),
                tw.treasury,
            ),
            None => continue,
        };
        let has_assembly = matches!(
            gov,
            GovernmentForm::MaritimeRepublic
                | GovernmentForm::FreeCharteredCity
                | GovernmentForm::PeasantCommune
        ) || has_parl
            || has_const;
        if !has_assembly || !world.rng.chance_pct(28) {
            continue;
        }

        // Gather 5..=9 voting senators/burgesses/tribunes from the town
        let voters: Vec<PersonId> = residents
            .into_iter()
            .filter(|&pid| {
                world.person(pid).is_some_and(|p| {
                    p.alive
                        && p.age >= 18
                        && !crate::people::is_imprisoned(world, pid)
                        && Some(pid) != ruler_opt
                        && (gov == GovernmentForm::PeasantCommune
                            || matches!(
                                p.role,
                                SocialRole::Burgher { .. }
                                    | SocialRole::LandedNoble { .. }
                                    | SocialRole::Clergy { .. }
                            ))
                })
            })
            .take(9)
            .collect();
        if voters.len() < 3 {
            continue;
        }

        let chamber = if gov == GovernmentForm::PeasantCommune {
            "People's Assembly"
        } else if has_parl || has_const {
            "Parliament"
        } else {
            "Senate"
        };

        let at_war = world.active_wars.iter().any(|w| w.involves(top_realm));
        let offensive_war = world
            .active_wars
            .iter()
            .any(|w| w.is_attacker_side(top_realm));

        #[derive(Copy, Clone, Eq, PartialEq)]
        enum BillKind {
            WarLevy,
            CivicWorksCharter,
            TaxReform,
            OffensiveWarApproval,
        }

        let bill_kind = if offensive_war || threat >= 35 {
            BillKind::OffensiveWarApproval
        } else if at_war && levy_law != ObligationLevel::High {
            BillKind::WarLevy
        } else if treasury >= 85 {
            BillKind::CivicWorksCharter
        } else {
            BillKind::TaxReform
        };

        let bill_name = match bill_kind {
            BillKind::WarLevy => "War Levy",
            BillKind::CivicWorksCharter => "Civic Works Charter",
            BillKind::TaxReform => "Tax Reform",
            BillKind::OffensiveWarApproval => "Offensive War Approval",
        };

        let mut yea = 0usize;
        let mut nay = 0usize;
        for vid in &voters {
            let Some(vp) = world.person(*vid) else {
                continue;
            };
            let op = ruler_opt
                .map(|r| crate::people::compute_opinion_breakdown(world, *vid, r).total)
                .unwrap_or(0);
            let support = match bill_kind {
                BillKind::TaxReform => {
                    if tax_law == ObligationLevel::High {
                        (vp.mind.just_vs_arbitrary as i16) + 20 - op / 4
                    } else {
                        op + (vp.mind.generous_vs_greedy as i16 / 2) - 20
                    }
                }
                BillKind::CivicWorksCharter => {
                    op / 2 + (vp.mind.just_vs_arbitrary as i16 / 2) + 18
                }
                BillKind::WarLevy => {
                    op + (vp.mind.brave_vs_cautious as i16 / 2) + 5
                }
                BillKind::OffensiveWarApproval => {
                    op + (vp.mind.brave_vs_cautious as i16 / 2) - (threat as i16 / 2) - 10
                }
            };
            if support >= 10 {
                yea += 1;
            } else {
                nay += 1;
            }
        }

        let passed = yea > nay;
        let verb = if passed { "passed" } else { "vetoed" };
        let summary = format!(
            "The {} of {} {} the {} ({} yea, {} nay)",
            chamber, tname, verb, bill_name, yea, nay
        );
        if let Some(tw) = world.town_mut(tid) {
            tw.senate_last_vote = Some(summary.clone());
        }

        let year = world.clock.year;
        match bill_kind {
            BillKind::WarLevy => {
                if passed {
                    if let Some(rt) = world.title_mut(top_realm) {
                        rt.levy_law = ObligationLevel::High;
                        rt.last_law_change_year = year;
                    }
                    if let Some(tw) = world.town_mut(tid) {
                        tw.garrison_strength = tw.garrison_strength.saturating_add(3).min(50);
                    }
                } else {
                    // Constitutional veto friction
                    if let Some(rt) = world.title_mut(top_realm) {
                        rt.levy_law = ObligationLevel::Low;
                    }
                    if let Some(r) = ruler_opt {
                        if let Some(rp) = world.person_mut(r) {
                            rp.stress = rp.stress.saturating_add(5).min(100);
                        }
                    }
                }
            }
            BillKind::CivicWorksCharter => {
                if passed {
                    // Spawn real conserved civic infra grant (25g to a needy realm town or local works)
                    let needy_town = crate::titles::realm_towns(world, top_realm)
                        .into_iter()
                        .filter(|&rtid| rtid != tid && world.town(rtid).is_some_and(|t| t.alive))
                        .min_by_key(|&rtid| {
                            world.town(rtid).map(|t| t.treasury).unwrap_or(u32::MAX)
                        });
                    if let Some(dest) = needy_town {
                        let moved = crate::economy::transfer_town_gold(world, tid, dest, 25);
                        if moved > 0 {
                            world.counters.crown_infra_grants =
                                world.counters.crown_infra_grants.saturating_add(1);
                            if let Some(dtw) = world.town_mut(dest) {
                                dtw.development = dtw.development.saturating_add(1);
                                dtw.unrest = dtw.unrest.saturating_sub(4);
                            }
                        }
                    } else if let Some(tw) = world.town_mut(tid) {
                        tw.development = tw.development.saturating_add(1);
                        tw.unrest = tw.unrest.saturating_sub(5);
                        world.counters.crown_infra_grants =
                            world.counters.crown_infra_grants.saturating_add(1);
                    }
                } else if let Some(tw) = world.town_mut(tid) {
                    tw.unrest = tw.unrest.saturating_add(2).min(100);
                }
            }
            BillKind::TaxReform => {
                if passed {
                    if let Some(rt) = world.title_mut(top_realm) {
                        rt.tax_law = if tax_law == ObligationLevel::High {
                            ObligationLevel::Normal
                        } else {
                            ObligationLevel::Low
                        };
                        rt.last_law_change_year = year;
                        if has_const && auth == AuthorityLevel::High {
                            rt.crown_authority = AuthorityLevel::Medium;
                            rt.legitimacy = (rt.legitimacy + 6).min(100);
                        }
                    }
                    if let Some(tw) = world.town_mut(tid) {
                        tw.unrest = tw.unrest.saturating_sub(8);
                    }
                } else {
                    if let Some(tw) = world.town_mut(tid) {
                        tw.unrest = tw.unrest.saturating_add(3).min(100);
                    }
                }
            }
            BillKind::OffensiveWarApproval => {
                if passed {
                    if let Some(tw) = world.town_mut(tid) {
                        tw.war_exhaustion = tw.war_exhaustion.saturating_sub(5);
                    }
                } else {
                    // Constitutional veto against offensive war: war exhaustion & ruler stress!
                    if let Some(tw) = world.town_mut(tid) {
                        tw.war_exhaustion = tw.war_exhaustion.saturating_add(8).min(100);
                        tw.unrest = tw.unrest.saturating_add(4).min(100);
                    }
                    if let Some(r) = ruler_opt {
                        if let Some(rp) = world.person_mut(r) {
                            rp.stress = rp.stress.saturating_add(6).min(100);
                        }
                    }
                }
            }
        }

        if world.rng.chance_pct(40) || !passed || bill_kind == BillKind::CivicWorksCharter {
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Politics,
                !passed && bill_kind == BillKind::OffensiveWarApproval,
                summary,
                format!("Assembly debate shaped crown policy in {}.", tname),
                Some(tid),
                Some(tile),
                ruler_opt.into_iter().collect(),
                None,
            );
        }
    }
}

/// Allows internal Vassal-on-Vassal Border Wars strictly under `Low` Crown Authority
/// within the SAME top realm (NEVER against foreign realms -> `vassal_foreign_war_drift == 0`!).
fn step_vassal_border_wars(world: &mut SimWorld) {
    let low_auth_realms: Vec<TitleId> = world
        .titles
        .iter()
        .filter(|t| {
            t.dissolved_year.is_none()
                && t.de_facto_liege.is_none()
                && t.crown_authority == AuthorityLevel::Low
        })
        .map(|t| t.id)
        .collect();

    for realm_id in low_auth_realms {
        let vassals = crate::titles::direct_vassal_titles(world, realm_id);
        if vassals.len() < 2 {
            continue;
        }
        if !world.rng.chance_pct(10) {
            continue;
        }
        'outer: for &va in &vassals {
            let Some(ha) = world.title(va).and_then(|t| t.holder) else {
                continue;
            };
            if world.inhabited_person == Some(ha)
                || !world.person(ha).is_some_and(|p| {
                    p.alive
                        && p.age >= 16
                        && !crate::people::is_imprisoned(world, ha)
                        && (p.mind.ambitious_vs_content > 20 || p.mind.brave_vs_cautious > 25)
                })
            {
                continue;
            }
            let Some(ta) = crate::titles::realm_capital_town(world, va) else {
                continue;
            };
            for &vb in &vassals {
                if va == vb {
                    continue;
                }
                let Some(hb) = world.title(vb).and_then(|t| t.holder) else {
                    continue;
                };
                if ha == hb {
                    continue;
                }
                let Some(tb) = crate::titles::realm_capital_town(world, vb) else {
                    continue;
                };
                if !crate::diplomacy::can_towns_interact(world, ta, tb, false, true) {
                    continue;
                }
                let op = crate::people::compute_opinion_breakdown(world, ha, hb).total;
                let war_score = crate::people::personality_decision_score(
                    world,
                    ha,
                    Some(hb),
                    crate::people::DecisionKind::War,
                );
                if (op <= -20 || war_score >= 28)
                    && crate::war::can_start_or_join_war(world, va, vb, WarType::BorderRaid).is_ok()
                {
                    if crate::war::declare_war(
                        world,
                        va,
                        vb,
                        WarType::BorderRaid,
                        Some(tb),
                        None,
                    )
                    .is_ok()
                    {
                        world.counters.vassal_border_wars =
                            world.counters.vassal_border_wars.saturating_add(1);
                        world.counters.personality_macro_events =
                            world.counters.personality_macro_events.saturating_add(1);
                    }
                    break 'outer;
                }
            }
        }
    }
}

/// Seasonal feudal contract adjustments (hooks & up to 2 Special Rights).
fn step_feudal_contracts(world: &mut SimWorld) {
    let hook_pairs: Vec<(crate::id::HookId, PersonId, PersonId)> = world
        .hooks
        .iter()
        .filter(|h| !h.spent && h.expires_year.is_none_or(|e| e > world.clock.year))
        .map(|h| (h.id, h.holder_id, h.target_id))
        .collect();

    for (hid, holder, target) in hook_pairs {
        if world.inhabited_person == Some(holder) {
            continue;
        }
        let Some(vt) = crate::titles::primary_title(world, holder) else {
            continue;
        };
        let top = crate::titles::top_liege(world, vt);
        if vt == top || world.title(top).and_then(|t| t.holder) != Some(target) {
            continue;
        }
        // Vassal spends Hook on liege to improve FeudalContract (lower tax or gain Special Right)
        let mut improved = false;
        if let Some(t) = world.title_mut(vt) {
            if let Some(ref mut c) = t.vassal_contract {
                if c.tax == ObligationLevel::High {
                    c.tax = ObligationLevel::Normal;
                    improved = true;
                } else if c.rights.len() < 2 {
                    if !c.rights.contains(&SpecialRight::TitleRevocationProtection) {
                        c.rights.insert(SpecialRight::TitleRevocationProtection);
                        improved = true;
                    } else if !c.rights.contains(&SpecialRight::GuaranteedCouncilSeat) {
                        c.rights.insert(SpecialRight::GuaranteedCouncilSeat);
                        improved = true;
                    }
                }
            }
        }
        if improved {
            if let Some(h) = world.hooks.get_mut(hid.index()) {
                h.spent = true;
            }
        }
    }
}

// ============================================================================
// Non-State Actors: Guilds (+ Strikes), Monastic/Holy Orders, Landless Camps
// ============================================================================

fn step_guilds(world: &mut SimWorld) {
    // 1. Organically charter Guilds: developed cities host up to 3 distinct GuildKinds (1 per kind/town!)
    let max_world_guilds = match world.rules.map_size {
        crate::types::WorldSize::Small | crate::types::WorldSize::Standard => 12,
        crate::types::WorldSize::Grand => 16,
        crate::types::WorldSize::Vast => 22,
        crate::types::WorldSize::Colossal | crate::types::WorldSize::Titanic => 30,
    };
    if world.guilds.len() < max_world_guilds {
        let candidate = world.towns.iter().find_map(|tw| {
            if !tw.alive || (!tw.known_techs.contains(&TechId::GuildCharters) && tw.development < 28) {
                return None;
            }
            let pop = tw.residents.len();
            let town_guild_cap = if tw.development >= 65 || pop >= 55 {
                3usize
            } else if tw.development >= 42 || pop >= 28 {
                2
            } else {
                1
            };
            let existing_kinds: Vec<GuildKind> = world
                .guilds
                .iter()
                .filter(|g| g.chapters.contains(&tw.id))
                .map(|g| g.kind)
                .collect();
            if existing_kinds.len() >= town_guild_cap {
                return None;
            }
            let preferred = [
                if tw.has_ocean_access {
                    GuildKind::Shipwrights
                } else {
                    GuildKind::Merchants
                },
                GuildKind::Merchants,
                GuildKind::SmithsAndMasons,
                GuildKind::WeaversAndArtisans,
            ];
            let kind = preferred
                .into_iter()
                .find(|k| !existing_kinds.contains(k))?;
            Some((tw.id, tw.name.clone(), kind))
        });

        if let Some((tid, tname, kind)) = candidate {
            let gname = match kind {
                GuildKind::Merchants => format!("{} Merchant Company", tname),
                GuildKind::SmithsAndMasons => format!("{} Iron & Stone Guild", tname),
                GuildKind::WeaversAndArtisans => format!("{} Artisans' Guild", tname),
                GuildKind::Shipwrights => format!("{} Shipwrights' League", tname),
            };
            let master = world.town(tid).and_then(|tw| {
                tw.residents.iter().copied().find(|&pid| {
                    world
                        .person(pid)
                        .is_some_and(|p| p.alive && matches!(p.role, SocialRole::Burgher { .. }))
                })
            });
            let mut chapters = BTreeSet::new();
            chapters.insert(tid);
            let mut members = BTreeSet::new();
            if let Some(m) = master {
                members.insert(m);
            }
            let gid = GuildId(world.guilds.len() as u32);
            world.economy_ledger.total_minted_gold = world
                .economy_ledger
                .total_minted_gold
                .saturating_add(40);
            world.guilds.push(Guild {
                id: gid,
                name: gname,
                kind,
                guildmaster: master,
                chapters,
                members,
                treasury: 40,
                power: 25,
                striking_towns: BTreeSet::new(),
            });
        }
    }

    // 2. Multi-town branch chapter expansion + upkeep, recruitment & Guild Strikes
    let guild_count = world.guilds.len();
    for g_idx in 0..guild_count {
        let g_kind = world.guilds[g_idx].kind;
        let g_power = world.guilds[g_idx].power;
        let g_chapters_len = world.guilds[g_idx].chapters.len();

        // Prosperous guilds open branch chapters in known trade-partner towns (up to 6 chapters/guild!)
        if g_power >= 28 && g_chapters_len < 6 && world.rng.chance_pct(24) {
            let cur_chaps: Vec<TownId> = world.guilds[g_idx].chapters.iter().copied().collect();
            let branch_target = cur_chaps.iter().find_map(|&src_tid| {
                let src = world.town(src_tid)?;
                src.trade_partners.iter().copied().find(|&pt| {
                    !world.guilds[g_idx].chapters.contains(&pt)
                        && !world
                            .guilds
                            .iter()
                            .any(|other| other.kind == g_kind && other.chapters.contains(&pt))
                        && world.town(pt).is_some_and(|ot| {
                            ot.alive
                                && ot.under_siege.is_none()
                                && (ot.development >= 24 || ot.residents.len() >= 18)
                                && (g_kind != GuildKind::Shipwrights || ot.has_ocean_access)
                        })
                })
            });
            if let Some(branch_tid) = branch_target {
                world.guilds[g_idx].chapters.insert(branch_tid);
                let gname = world.guilds[g_idx].name.clone();
                let bname = world.town(branch_tid).map(|t| t.name.clone()).unwrap_or_default();
                let btile = world.town(branch_tid).map(|t| t.center);
                let gm = world.guilds[g_idx].guildmaster;
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Economy,
                    false,
                    format!("{} opened a guild chapter in {}", gname, bname),
                    "Growing inter-city commerce expanded guild chapters across partner towns.".to_string(),
                    Some(branch_tid),
                    btile,
                    gm.into_iter().collect(),
                    None,
                );
            }
        }

        let chapters: Vec<TownId> = world.guilds[g_idx].chapters.iter().copied().collect();
        for tid in chapters {
            let Some((tw_alive, barony_title, residents)) = world
                .town(tid)
                .map(|tw| (tw.alive, tw.barony_title, tw.residents.clone()))
            else {
                continue;
            };
            if !tw_alive {
                world.guilds[g_idx].chapters.remove(&tid);
                world.guilds[g_idx].striking_towns.remove(&tid);
                continue;
            }
            // Recruit local burghers
            let burghers: Vec<PersonId> = residents
                .into_iter()
                .filter(|&pid| {
                    world
                        .person(pid)
                        .is_some_and(|p| p.alive && matches!(p.role, SocialRole::Burgher { .. }))
                })
                .take(8)
                .collect();
            for b in burghers {
                world.guilds[g_idx].members.insert(b);
            }
            if world.guilds[g_idx].guildmaster.is_none() {
                world.guilds[g_idx].guildmaster = world.guilds[g_idx].members.iter().next().copied();
            }

            // Guild Strike check when taxes are High without CoinageTradeRights
            let top = crate::titles::top_liege(world, barony_title);
            let high_tax = world
                .title(top)
                .is_some_and(|t| t.tax_law == ObligationLevel::High);
            let chartered = world
                .title(top)
                .is_some_and(|t| t.government == GovernmentForm::FreeCharteredCity)
                || world
                    .title(barony_title)
                    .and_then(|t| t.vassal_contract.as_ref())
                    .is_some_and(|c| c.rights.contains(&SpecialRight::CoinageTradeRights));
            if high_tax && !chartered && world.guilds[g_idx].power >= 30 {
                if world.guilds[g_idx].striking_towns.insert(tid) {
                    if let Some(mt) = world.town_mut(tid) {
                        mt.guild_strike_active = true;
                        mt.unrest = mt.unrest.saturating_add(10).min(100);
                    }
                    let gname = world.guilds[g_idx].name.clone();
                    let tname = world.town(tid).map(|t| t.name.clone()).unwrap_or_default();
                    let tile = world.town(tid).map(|t| t.center);
                    crate::chronicle::log_chronicle(
                        world,
                        ChronicleCategory::Economy,
                        false,
                        format!("{} declared a Guild Strike in {}", gname, tname),
                        "Protested harsh crown taxation without chartered trade rights.".to_string(),
                        Some(tid),
                        tile,
                        world.guilds[g_idx].guildmaster.into_iter().collect(),
                        None,
                    );
                }
            } else if world.guilds[g_idx].striking_towns.remove(&tid) {
                if let Some(mt) = world.town_mut(tid) {
                    mt.guild_strike_active = false;
                }
            }

            // Active Guild Chest Spending (100% conserved gold transfers!):
            let gid = world.guilds[g_idx].id;

            // A) 0 IronOre / Wool -> 15g import bounty!
            let missing_good = match g_kind {
                GuildKind::SmithsAndMasons => {
                    if world.town(tid).is_some_and(|t| t.stockpiles[crate::types::GoodKind::IronOre as usize] == 0) {
                        Some(crate::types::GoodKind::IronOre)
                    } else {
                        None
                    }
                }
                GuildKind::WeaversAndArtisans => {
                    if world.town(tid).is_some_and(|t| t.stockpiles[crate::types::GoodKind::Wool as usize] == 0) {
                        Some(crate::types::GoodKind::Wool)
                    } else {
                        None
                    }
                }
                GuildKind::Merchants => {
                    if world.town(tid).is_some_and(|t| t.stockpiles[crate::types::GoodKind::IronOre as usize] == 0) {
                        Some(crate::types::GoodKind::IronOre)
                    } else if world.town(tid).is_some_and(|t| t.stockpiles[crate::types::GoodKind::Wool as usize] == 0) {
                        Some(crate::types::GoodKind::Wool)
                    } else {
                        None
                    }
                }
                GuildKind::Shipwrights => None,
            };
            if let Some(good) = missing_good {
                if world.guilds[g_idx].treasury >= 15 {
                    let good_idx = good as usize;
                    let supplier = world.town(tid).and_then(|tw| {
                        tw.known_towns.iter().copied().find(|&pt| {
                            pt != tid
                                && world.town(pt).is_some_and(|ot| ot.alive && ot.stockpiles[good_idx] >= 3)
                                && crate::diplomacy::can_towns_interact(world, tid, pt, true, false)
                        })
                    });
                    if let Some(sup_tid) = supplier {
                        let paid = crate::economy::transfer_town_guild_gold(world, sup_tid, gid, 15, false);
                        if paid > 0 {
                            if let Some(st) = world.town_mut(sup_tid) {
                                st.stockpiles[good_idx] = st.stockpiles[good_idx].saturating_sub(2);
                            }
                            if let Some(dt) = world.town_mut(tid) {
                                dt.stockpiles[good_idx] = dt.stockpiles[good_idx].saturating_add(2);
                            }
                            world.economy_ledger.total_trade_volume_gold = world
                                .economy_ledger
                                .total_trade_volume_gold
                                .saturating_add(paid as u64);
                        }
                    } else {
                        let paid = crate::economy::transfer_town_guild_gold(world, tid, gid, 15, false);
                        if paid > 0 {
                            if let Some(dt) = world.town_mut(tid) {
                                dt.market_prices[good_idx] = dt.market_prices[good_idx].saturating_add(4).min(80);
                            }
                        }
                    }
                }
            }

            // B) Treasury >= 150g purchases `SpecialRight::CoinageTradeRights` from cash-strapped crown!
            if world.guilds[g_idx].treasury >= 150 && !chartered {
                let cap_opt = crate::titles::realm_capital_town(world, top);
                let cash_strapped = cap_opt.is_some_and(|cid| {
                    world
                        .town(cid)
                        .is_some_and(|ct| ct.treasury < 90 || ct.debt_total > 0)
                });
                let can_buy = cash_strapped
                    && world
                        .title(barony_title)
                        .and_then(|t| t.vassal_contract.as_ref())
                        .is_some_and(|c| c.rights.len() < 2 && !c.rights.contains(&SpecialRight::CoinageTradeRights));
                if can_buy {
                    if let Some(cap_tid) = cap_opt {
                        let paid = crate::economy::transfer_town_guild_gold(world, cap_tid, gid, 80, false);
                        if paid >= 80 {
                            if let Some(bt) = world.title_mut(barony_title) {
                                if let Some(ref mut c) = bt.vassal_contract {
                                    c.rights.insert(SpecialRight::CoinageTradeRights);
                                }
                            }
                            world.guilds[g_idx].striking_towns.remove(&tid);
                            if let Some(mt) = world.town_mut(tid) {
                                mt.guild_strike_active = false;
                                mt.unrest = mt.unrest.saturating_sub(8);
                            }
                            let gname = world.guilds[g_idx].name.clone();
                            let tname = world.town(tid).map(|t| t.name.clone()).unwrap_or_default();
                            let tile = world.town(tid).map(|t| t.center);
                            crate::chronicle::log_chronicle(
                                world,
                                ChronicleCategory::Economy,
                                false,
                                format!("{} purchased Coinage & Trade Rights in {} for 80g", gname, tname),
                                "A cash-strapped crown sold chartered coinage and trade privileges to the guild.".to_string(),
                                Some(tid),
                                tile,
                                world.guilds[g_idx].guildmaster.into_iter().collect(),
                                None,
                            );
                        }
                    }
                }
            }

            // C) Treasury > 120g invests conserved gold into matching workshop/dock/ship repairs OR apprentice Master buyouts!
            if world.guilds[g_idx].treasury > 120 {
                // First try apprentice Master buyout (25g guild -> town treasury, graduate apprentice to Burgher!)
                let apprentice_target = world.town(tid).and_then(|tw| {
                    tw.properties.iter().copied().find_map(|prid| {
                        let pr = world.properties.get(prid.index())?;
                        let &app = pr.apprentices.first()?;
                        if world.person(app).is_some_and(|p| p.alive && p.age >= 18) {
                            Some((prid, app))
                        } else {
                            None
                        }
                    })
                });
                if let Some((prid, app_id)) = apprentice_target {
                    let paid = crate::economy::transfer_town_guild_gold(world, tid, gid, 25, false);
                    if paid > 0 {
                        if let Some(pr) = world.properties.get_mut(prid.index()) {
                            pr.apprentices.retain(|&id| id != app_id);
                        }
                        if let Some(ap) = world.person_mut(app_id) {
                            let craft = match g_kind {
                                GuildKind::Merchants => crate::types::CraftKind::Merchant,
                                GuildKind::SmithsAndMasons => crate::types::CraftKind::Blacksmith,
                                GuildKind::WeaversAndArtisans => crate::types::CraftKind::Weaver,
                                GuildKind::Shipwrights => crate::types::CraftKind::Shipwright,
                            };
                            if !matches!(ap.role, SocialRole::Ruler { .. }) {
                                ap.role = SocialRole::Burgher {
                                    craft,
                                    rank: crate::types::BurgherRank::Master,
                                };
                            }
                            ap.skills.crafting = ap.skills.crafting.saturating_add(8).min(100);
                            ap.prestige += 15;
                        }
                        world.guilds[g_idx].members.insert(app_id);
                    }
                } else {
                    // Otherwise repair matching Ship/Dock/Workshop building (conserved 30g guild -> town treasury)
                    let mut repaired = false;
                    if g_kind == GuildKind::Shipwrights {
                        if let Some(s_idx) = world
                            .ships
                            .iter()
                            .position(|s| s.active && s.owner_town == Some(tid) && s.hull < 90)
                        {
                            let paid = crate::economy::transfer_town_guild_gold(world, tid, gid, 25, false);
                            if paid > 0 {
                                world.ships[s_idx].hull = 100;
                                repaired = true;
                            }
                        }
                    }
                    if !repaired {
                        let matching_b = world.town(tid).and_then(|tw| {
                            tw.buildings.iter().copied().find(|&bid| {
                                world.buildings.get(bid.index()).is_some_and(|b| {
                                    b.condition < 90
                                        && match g_kind {
                                            GuildKind::Merchants => b.kind == crate::types::BuildingKind::Market,
                                            GuildKind::SmithsAndMasons => matches!(
                                                b.kind,
                                                crate::types::BuildingKind::Smithy | crate::types::BuildingKind::Kiln
                                            ),
                                            GuildKind::WeaversAndArtisans => {
                                                b.kind == crate::types::BuildingKind::Weaver
                                            }
                                            GuildKind::Shipwrights => b.kind == crate::types::BuildingKind::Dock,
                                        }
                                })
                            })
                        });
                        if let Some(bid) = matching_b {
                            let paid = crate::economy::transfer_town_guild_gold(world, tid, gid, 30, false);
                            if paid > 0 {
                                if let Some(b) = world.buildings.get_mut(bid.index()) {
                                    b.condition = 100;
                                }
                            }
                        } else if world.guilds[g_idx].treasury >= 140 {
                            let paid = crate::economy::transfer_town_guild_gold(world, tid, gid, 30, false);
                            if paid > 0 {
                                if let Some(tw) = world.town_mut(tid) {
                                    tw.development = tw.development.saturating_add(1);
                                }
                            }
                        }
                    }
                }
            }
        }
        let m_cnt = world.guilds[g_idx].members.len() as u8;
        world.guilds[g_idx].power = (20 + m_cnt.saturating_mul(4)).min(95);
    }
}

fn step_holy_orders(world: &mut SimWorld) {
    // Organically found a Monastic or Holy Order for any living faith with >= 2 towns
    let faith_ids: Vec<crate::id::FaithId> = world.faiths.iter().map(|f| f.id).collect();
    for fid in faith_ids {
        if world.orders.iter().any(|o| o.faith_id == fid) {
            continue;
        }
        let faith_towns: Vec<TownId> = world
            .towns
            .iter()
            .filter(|t| t.alive && t.faith_id == Some(fid))
            .map(|t| t.id)
            .collect();
        if faith_towns.len() < 2 {
            continue;
        }
        let Some(f) = world.faith(fid).cloned() else {
            continue;
        };
        let cmd_town = f
            .holy_site_town
            .filter(|&tid| world.town(tid).is_some_and(|t| t.alive))
            .unwrap_or(faith_towns[0]);
        let kind = if f.doctrines.contains(&Doctrine::WarriorClergy) {
            OrderKind::HolyKnights
        } else {
            OrderKind::MonasticScholars
        };
        let short_faith = f
            .name
            .strip_prefix("Order of ")
            .or_else(|| f.name.strip_prefix("Church of "))
            .or_else(|| f.name.strip_prefix("Way of "))
            .or_else(|| f.name.strip_prefix("Covenant of "))
            .unwrap_or(&f.name);
        let order_name = match kind {
            OrderKind::HolyKnights => format!("Knights of {}", short_faith),
            OrderKind::MonasticScholars => format!("Abbey of {}", short_faith),
        };
        let gm = world.town(cmd_town).and_then(|tw| {
            tw.residents.iter().copied().find(|&pid| {
                world.person(pid).is_some_and(|p| {
                    p.alive && p.age >= 18 && p.faith_id == Some(fid) && !crate::titles::is_sitting_ruler(world, pid)
                })
            })
        });
        let mut members = BTreeSet::new();
        if let Some(g) = gm {
            members.insert(g);
            crate::people::promote_to_ruler_or_noble(
                world,
                g,
                SocialRole::Clergy {
                    faith: fid,
                    is_head: false,
                },
            );
        }
        let oid = OrderId(world.orders.len() as u32);
        world.economy_ledger.total_minted_gold = world
            .economy_ledger
            .total_minted_gold
            .saturating_add(60);
        world.orders.push(HolyOrder {
            id: oid,
            name: order_name.clone(),
            kind,
            faith_id: fid,
            grandmaster: gm,
            commandery_town: cmd_town,
            members,
            troops: if kind == OrderKind::HolyKnights { 35 } else { 15 },
            treasury: 60,
        });
        let tile = world.town(cmd_town).map(|t| t.center);
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Faith,
            false,
            format!("{} was established", order_name),
            format!("Founded to serve {} across {}.", f.name, text::plural(faith_towns.len(), "town", "towns")),
            Some(cmd_town),
            tile,
            gm.into_iter().collect(),
            None,
        );
    }

    // Seasonal Holy Order troop/plague-relief upkeep
    for o_idx in 0..world.orders.len() {
        let cmd = world.orders[o_idx].commandery_town;
        let kind = world.orders[o_idx].kind;
        if let Some(tw) = world.town_mut(cmd) {
            if tw.alive {
                if kind == OrderKind::MonasticScholars && tw.plague_severity > 0 {
                    tw.plague_severity = tw.plague_severity.saturating_sub(6);
                }
                world.orders[o_idx].troops = world.orders[o_idx].troops.saturating_add(3).min(120);
            }
        }
    }
}

/// Checks whether `(x, y)` is strictly valid off-road wilderness for a `LandlessCamp`:
/// dry walkable land, no building, no road, no wall, no mythic site, and Chebyshev distance `>= 6`
/// from every living town center (`camp_inside_town_or_on_road == 0`).
/// Returns the minimum safe camp clearance radius around `tw` (strictly outside expanded stone walls!).
#[inline]
pub fn town_camp_exclusion_radius(tw: &crate::types::Town) -> u16 {
    let wall_r = tw
        .wall_tiles
        .iter()
        .map(|&(wx, wy)| wx.abs_diff(tw.center.0).max(wy.abs_diff(tw.center.1)))
        .max()
        .unwrap_or(0);
    wall_r.saturating_add(2).max(6)
}

pub fn is_valid_wilderness_camp_tile(world: &SimWorld, x: u16, y: u16) -> bool {
    if !world.in_bounds(x as i32, y as i32) || !crate::topology::is_passable_on_foot(world, x, y) {
        return false;
    }
    let tile = world.tile(x, y);
    if tile.terrain == crate::types::TerrainKind::River
        || tile.building.is_some()
        || tile.road != crate::types::RoadTier::None
        || tile.wall != crate::types::WallKind::None
        || tile.site.is_some()
    {
        return false;
    }
    for tw in &world.towns {
        if tw.alive {
            let dist = tw.center.0.abs_diff(x).max(tw.center.1.abs_diff(y));
            if dist < 6 {
                return false;
            }
            if dist < 28 && !tw.wall_tiles.is_empty() && dist < town_camp_exclusion_radius(tw) {
                return false;
            }
        }
    }
    true
}

/// Finds a deterministic wilderness off-road tile strictly outside ALL town walls (`road == None`,
/// `building == None`), strongly preferring deep wilderness (`>= 12` tiles from every living town)
/// sitting 2–4 tiles off an active inter-town road / trade route on `home_town`'s landmass.
pub fn find_wilderness_offroad_camp_tile(world: &SimWorld, home_town: TownId) -> Option<(u16, u16)> {
    let (center, lm) = world.town(home_town).map(|t| (t.center, t.landmass_id))?;
    let mut far_wild_fallback: Option<(u16, u16)> = None;
    let mut near_road_fallback: Option<(u16, u16)> = None;
    let mut any_fallback: Option<(u16, u16)> = None;

    for r in 7i32..=44 {
        for dx in -r..=r {
            for dy in [-r, r] {
                let nx = center.0 as i32 + dx;
                let ny = center.1 as i32 + dy;
                if !world.in_bounds(nx, ny) {
                    continue;
                }
                let (ux, uy) = (nx as u16, ny as u16);
                let tidx = world.tile_idx(ux, uy);
                if lm != 0 && world.topology.landmass_id.get(tidx).copied().unwrap_or(0) != lm {
                    continue;
                }
                if !is_valid_wilderness_camp_tile(world, ux, uy) {
                    continue;
                }
                let far_from_all_towns = world.towns.iter().all(|tw| {
                    !tw.alive
                        || tw.center.0.abs_diff(ux).max(tw.center.1.abs_diff(uy))
                            >= town_camp_exclusion_radius(tw).max(12)
                });
                let near_road = (-4i32..=4).any(|rx| {
                    (-4i32..=4).any(|ry| {
                        let d = rx.abs().max(ry.abs());
                        (2..=4).contains(&d)
                            && world.in_bounds(nx + rx, ny + ry)
                            && world.tile((nx + rx) as u16, (ny + ry) as u16).road
                                != crate::types::RoadTier::None
                    })
                });
                if far_from_all_towns && near_road {
                    return Some((ux, uy));
                }
                if far_from_all_towns && far_wild_fallback.is_none() {
                    far_wild_fallback = Some((ux, uy));
                } else if near_road && near_road_fallback.is_none() {
                    near_road_fallback = Some((ux, uy));
                } else if any_fallback.is_none() {
                    any_fallback = Some((ux, uy));
                }
            }
        }
    }
    far_wild_fallback.or(near_road_fallback).or(any_fallback)
}

fn is_outlaw_temperament(p: &crate::types::Person, town_unrest: u8) -> bool {
    // NEVER turn Just or Generous peaceful citizens into Outlaws!
    if p.traits.contains(&Trait::Just) || p.traits.contains(&Trait::Generous) {
        return false;
    }
    p.traits.contains(&Trait::Cruel)
        || p.traits.contains(&Trait::Greedy)
        || p.traits.contains(&Trait::Deceitful)
        || p.traits.contains(&Trait::Wrathful)
        || p.traits.contains(&Trait::Arbitrary)
        || p.mind.just_vs_arbitrary < -15
        || p.mind.honest_vs_deceitful < -15
        || p.exiled_from.is_some()
        || matches!(p.role, SocialRole::Outcast { .. })
        || town_unrest >= 45
}

/// Strips all owned properties, home property, and tenant/apprentice ties from an outlaw
/// (`outlaw_owned_properties == 0`), matching `travel::banish_person`.
pub(crate) fn strip_outlaw_properties(world: &mut SimWorld, person_id: PersonId) {
    for prop in &mut world.properties {
        prop.tenants.retain(|&id| id != person_id);
        prop.apprentices.retain(|&id| id != person_id);
        if prop.owner_id == Some(person_id) {
            prop.owner_id = None;
        }
    }
    if let Some(p) = world.person_mut(person_id) {
        p.owned_properties.clear();
        p.home_property = None;
    }
}

fn step_landless_camps(world: &mut SimWorld) {
    // 0. Authoritative Outlaw property hygiene: living Outlaws must never retain civic properties
    let outlaw_with_props: Vec<PersonId> = world
        .people
        .iter()
        .filter(|p| {
            p.alive
                && matches!(
                    p.role,
                    SocialRole::Outcast {
                        kind: OutcastKind::Outlaw
                    }
                )
                && (p.home_property.is_some() || !p.owned_properties.is_empty())
        })
        .map(|p| p.id)
        .collect();
    for oid in outlaw_with_props {
        strip_outlaw_properties(world, oid);
    }
    // 0b. LandlessDomicile gold conservation (`domicile_gold_conservation == 0`):
    //     any inactive domicile with leftover treasury returns gold to its living leader or records destruction.
    for d_idx in 0..world.domiciles.len() {
        if !world.domiciles[d_idx].active && world.domiciles[d_idx].treasury > 0 {
            let leftover = world.domiciles[d_idx].treasury;
            let lid = world.domiciles[d_idx].leader_id;
            world.domiciles[d_idx].treasury = 0;
            let paid = if let Some(p) = world.person_mut(lid) {
                if p.alive {
                    p.wealth = p.wealth.saturating_add(leftover);
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if !paid {
                world.economy_ledger.total_destroyed_gold = world
                    .economy_ledger
                    .total_destroyed_gold
                    .saturating_add(leftover as u64);
            }
        }
    }

    // 1. Cap active LandlessCamps cleanly (<= 8 Grand / <= 6 Standard), ALWAYS spawn 2..=4 members
    //    on strict off-road wilderness tiles (`one_member_camps == 0`, `camp_inside_town_or_on_road == 0`).
    let max_active = match world.rules.map_size {
        crate::types::WorldSize::Small | crate::types::WorldSize::Standard => 6,
        crate::types::WorldSize::Grand => 8,
        crate::types::WorldSize::Vast => 12,
        crate::types::WorldSize::Colossal => 16,
        crate::types::WorldSize::Titanic => 20,
    };
    let camp_start = world.first_active_camp.min(world.camps.len());
    let active_camps = world.camps[camp_start..].iter().filter(|c| c.active).count();
    if active_camps < max_active && world.camps.len() < 48 && world.clock.year >= 8 && world.rng.chance_pct(16) {
        let living_towns: Vec<TownId> = world
            .towns
            .iter()
            .filter(|t| t.alive && t.residents.len() >= 14)
            .map(|t| t.id)
            .collect();
        if let Some(&pick_town) = world.rng.choose(&living_towns) {
            // Causal mobile camp triggers (NO blind `camps.len() % 3`!):
            // - OutlawBand: starving/low-food towns, high unrest, war scars/deserters, or exiles
            // - AdventurerBand: towns with active rumor_leads or nearby ruins / mythic sites
            // - MercenaryCompany: towns with combat veterans / ImpoverishedGentry & reachable known towns
            let (town_unrest, low_food, war_scarred, has_rumors, has_reachable_partners, has_veterans) =
                world
                    .town(pick_town)
                    .map(|tw| {
                        let lm = tw.landmass_id;
                        let reachable = tw.known_towns.iter().any(|&kt| {
                            world
                                .town(kt)
                                .is_some_and(|ot| ot.alive && (lm == 0 || ot.landmass_id == lm))
                        });
                        let vets = tw.residents.iter().any(|&pid| {
                            world.person(pid).is_some_and(|p| {
                                p.alive
                                    && (18..=45).contains(&p.age)
                                    && (p.skills.combat >= 32
                                        || matches!(p.role, SocialRole::ImpoverishedGentry { .. }))
                            })
                        });
                        let near_site_or_ruin = !tw.rumor_leads.is_empty()
                            || world.ruins.iter().any(|r| {
                                crate::travel::chebyshev_dist(tw.center, r.tile) <= 32
                            })
                            || world.mythic_sites.iter().any(|s| {
                                crate::travel::chebyshev_dist(tw.center, s.tile) <= 32
                            });
                        (
                            tw.unrest,
                            tw.granary_food < 18 || tw.food_price_bp >= 190,
                            tw.war_scar_seasons > 0,
                            near_site_or_ruin,
                            reachable,
                            vets,
                        )
                    })
                    .unwrap_or((0, false, false, false, false, false));

            let kind_opt = if low_food || town_unrest >= 35 || war_scarred {
                Some(CampKind::OutlawBand)
            } else if has_rumors && world.rng.chance_pct(55) {
                Some(CampKind::AdventurerBand)
            } else if has_veterans && has_reachable_partners {
                Some(CampKind::MercenaryCompany)
            } else if has_rumors {
                Some(CampKind::AdventurerBand)
            } else {
                None
            };
            if let Some(kind) = kind_opt {
            let candidates: Vec<PersonId> = world
                .town(pick_town)
                .map(|tw| {
                    tw.residents
                        .iter()
                        .copied()
                        .filter(|&pid| {
                            let Some(p) = world.person(pid) else {
                                return false;
                            };
                            if !p.alive
                                || p.age < 18
                                || p.age > 45
                                || p.occupation_locked
                                || crate::titles::is_sitting_ruler(world, pid)
                                || crate::people::is_imprisoned(world, pid)
                                || world.camps[camp_start..].iter().any(|c| c.active && c.members.contains(&pid))
                            {
                                return false;
                            }
                            let role_ok = matches!(
                                p.role,
                                SocialRole::ImpoverishedGentry { .. }
                                    | SocialRole::Outcast { .. }
                                    | SocialRole::Commoner { .. }
                            );
                            if !role_ok {
                                return false;
                            }
                            if kind == CampKind::OutlawBand {
                                is_outlaw_temperament(p, town_unrest)
                            } else {
                                p.skills.combat >= 26
                            }
                        })
                        .take(4)
                        .collect()
                })
                .unwrap_or_default();

            if candidates.len() >= 2 {
                if let Some(camp_tile) = find_wilderness_offroad_camp_tile(world, pick_town) {
                    let leader_id = candidates[0];
                    let name = if kind == CampKind::OutlawBand {
                        generate_bandit_company_name(world, pick_town)
                    } else {
                        let camp_names = [
                            "Free Company of the Red Spear",
                            "Ironbound Sellswords",
                            "Wayfarer Band of the North",
                            "Ashen Wolves",
                            "Silver Lance Company",
                            "Golden Banner Adventurers",
                        ];
                        camp_names[world.camps.len() % camp_names.len()].to_string()
                    };
                    let cid = CampId(world.camps.len() as u32);
                    let outcast_kind = match kind {
                        CampKind::MercenaryCompany => OutcastKind::Mercenary,
                        CampKind::AdventurerBand => OutcastKind::Adventurer,
                        CampKind::OutlawBand => OutcastKind::Outlaw,
                    };
                    for &mid in &candidates {
                        if let Some(p) = world.person_mut(mid) {
                            p.role = SocialRole::Outcast { kind: outcast_kind };
                            p.tile = camp_tile;
                            p.prev_tile = camp_tile;
                            if outcast_kind == OutcastKind::Outlaw && p.exiled_from.is_none() {
                                p.exiled_from = Some(pick_town);
                            }
                            p.activity = ActivityMode::InFieldMission {
                                mission: crate::types::FieldMission {
                                    kind: crate::types::FieldMissionKind::CampMarch(cid),
                                    origin_town: pick_town,
                                    target_tile: camp_tile,
                                    rations_days: 20,
                                    camped_tonight: false,
                                    sponsor_id: None,
                                    returning_home: false,
                                    path: Vec::new(),
                                    discovered_towns: Vec::new(),
        pending_proposal: None,
        target_realm: None,
                                },
                            };
                        }
                        crate::travel::register_field_traveler(world, mid);
                        if outcast_kind == OutcastKind::Outlaw {
                            strip_outlaw_properties(world, mid);
                            let extra_towns = world
                                .person(mid)
                                .map(|p| (p.home_town, p.exiled_from));
                            if let Some(tw) = world.town_mut(pick_town) {
                                tw.residents.retain(|&r| r != mid);
                            }
                            if let Some((ht, ex)) = extra_towns {
                                if let Some(tw) = world.town_mut(ht) {
                                    tw.residents.retain(|&r| r != mid);
                                }
                                if let Some(et) = ex {
                                    if let Some(tw) = world.town_mut(et) {
                                        tw.residents.retain(|&r| r != mid);
                                    }
                                }
                            }
                            let bt = world
                                .person(mid)
                                .and_then(|p| p.exiled_from)
                                .unwrap_or(pick_town);
                            crate::travel::enforce_exile_integrity_for_person(world, mid, bt);
                        }
                    }
                    world.economy_ledger.total_minted_gold = world
                        .economy_ledger
                        .total_minted_gold
                        .saturating_add(30);
                    world.camps.push(LandlessCamp {
                        id: cid,
                        name,
                        kind,
                        leader_id,
                        members: candidates,
                        tile: camp_tile,
                        target_tile: camp_tile,
                        treasury: 30,
                        rations_days: 20,
                        hired_by: None,
                        unpaid_seasons: 0,
                        active_contract: None,
                        active: true,
                    });
                }
            }
            }
        }
    }

    // 2. Enforce camp invariants (`one_member_camps == 0`, `camp_inside_town_or_on_road == 0`,
    //    `outlaw_inside_town == 0`) & Mercenary contract upkeep / mutiny!
    let camp_count = world.camps.len();
    let camp_start = world.first_active_camp.min(camp_count);
    for c_idx in camp_start..camp_count {
        if !world.camps[c_idx].active {
            continue;
        }
        // Prune dead/imprisoned members
        let live_members: Vec<PersonId> = world.camps[c_idx]
            .members
            .iter()
            .copied()
            .filter(|&pid| {
                world
                    .person(pid)
                    .is_some_and(|p| p.alive && !crate::people::is_imprisoned(world, pid))
            })
            .collect();
        world.camps[c_idx].members = live_members;
        if world.camps[c_idx].members.len() < 2 {
            // Disband understrength camp cleanly so zero 1-member camps persist!
            let remaining = world.camps[c_idx].members.clone();
            let c_kind = world.camps[c_idx].kind;
            let leftover_gold = world.camps[c_idx].treasury;
            world.camps[c_idx].treasury = 0;
            world.camps[c_idx].active = false;
            world.camps[c_idx].hired_by = None;
            world.camps[c_idx].active_contract = None;
            if leftover_gold > 0 {
                if let Some(&first_m) = remaining.first() {
                    if let Some(p) = world.person_mut(first_m) {
                        p.wealth = p.wealth.saturating_add(leftover_gold);
                    }
                } else {
                    world.economy_ledger.total_destroyed_gold = world
                        .economy_ledger
                        .total_destroyed_gold
                        .saturating_add(leftover_gold as u64);
                }
            }
            for pid in remaining {
                if c_kind == CampKind::OutlawBand {
                    strip_outlaw_properties(world, pid);
                    let info = world
                        .person(pid)
                        .map(|p| (p.exiled_from.unwrap_or(p.home_town), p.tile));
                    if let Some((from, cur_tile)) = info {
                        if let Some(tw) = world.town_mut(from) {
                            tw.residents.retain(|&r| r != pid);
                        }
                        let too_close = world.town(from).is_some_and(|t| {
                            t.alive
                                && cur_tile.0.abs_diff(t.center.0) <= 4
                                && cur_tile.1.abs_diff(t.center.1) <= 4
                        });
                        let use_tile = if too_close {
                            crate::travel::find_outside_town_walkable_tile(world, from, 4)
                        } else {
                            cur_tile
                        };
                        if let Some(p) = world.person_mut(pid) {
                            p.exiled_from = Some(from);
                            p.prev_tile = use_tile;
                            p.tile = use_tile;
                            p.activity = ActivityMode::WildernessExile {
                                banished_from: from,
                                camp_tile: use_tile,
                            };
                        }
                        crate::travel::register_field_traveler(world, pid);
                    }
                }
            }
            continue;
        }
        if !world.camps[c_idx].members.contains(&world.camps[c_idx].leader_id) {
            world.camps[c_idx].leader_id = world.camps[c_idx].members[0];
        }

        // Keep camp tile strictly in valid off-road wilderness (`dist >= 6` from towns, `road == None`)
        let c_tile = world.camps[c_idx].tile;
        if !is_valid_wilderness_camp_tile(world, c_tile.0, c_tile.1) {
            let ref_town = world
                .person(world.camps[c_idx].leader_id)
                .map(|p| p.home_town)
                .or_else(|| world.towns.iter().find(|t| t.alive).map(|t| t.id));
            if let Some(new_tile) =
                ref_town.and_then(|rt| find_wilderness_offroad_camp_tile(world, rt))
            {
                world.camps[c_idx].tile = new_tile;
                world.camps[c_idx].target_tile = new_tile;
                let members = world.camps[c_idx].members.clone();
                for pid in members {
                    if let Some(p) = world.person_mut(pid) {
                        p.tile = new_tile;
                        p.prev_tile = new_tile;
                    }
                }
            } else {
                let leftover_gold = world.camps[c_idx].treasury;
                world.camps[c_idx].treasury = 0;
                world.camps[c_idx].active = false;
                if leftover_gold > 0 {
                    let lid = world.camps[c_idx].leader_id;
                    let paid_leader = if let Some(p) = world.person_mut(lid) {
                        if p.alive {
                            p.wealth = p.wealth.saturating_add(leftover_gold);
                            true
                        } else {
                            false
                        }
                    } else {
                        false
                    };
                    if !paid_leader {
                        world.economy_ledger.total_destroyed_gold = world
                            .economy_ledger
                            .total_destroyed_gold
                            .saturating_add(leftover_gold as u64);
                    }
                }
                continue;
            }
        }

        // Ensure zero OutlawBand members ever sit inside any town's `residents` or `InTown` activity!
        if world.camps[c_idx].kind == CampKind::OutlawBand {
            let c_tile = world.camps[c_idx].tile;
            let cid = world.camps[c_idx].id;
            let members = world.camps[c_idx].members.clone();
            for pid in members {
                strip_outlaw_properties(world, pid);
                for tw in &mut world.towns {
                    tw.residents.retain(|&r| r != pid);
                }
                let mut became_field = false;
                if let Some(p) = world.person_mut(pid) {
                    if matches!(p.activity, ActivityMode::InTown { .. }) {
                        p.tile = c_tile;
                        p.prev_tile = c_tile;
                        p.activity = ActivityMode::InFieldMission {
                            mission: crate::types::FieldMission {
                                kind: crate::types::FieldMissionKind::CampMarch(cid),
                                origin_town: p.home_town,
                                target_tile: c_tile,
                                rations_days: 20,
                                camped_tonight: false,
                                sponsor_id: None,
                                returning_home: false,
                                path: Vec::new(),
                                discovered_towns: Vec::new(),
        pending_proposal: None,
        target_realm: None,
                            },
                        };
                        became_field = true;
                    }
                }
                if became_field {
                    crate::travel::register_field_traveler(world, pid);
                }
            }
        }
        world.camps[c_idx].rations_days = world.camps[c_idx].rations_days.max(12);

        if world.camps[c_idx].kind != CampKind::MercenaryCompany {
            continue;
        }
        if let Some(employer) = world.camps[c_idx].hired_by {
            let cap = crate::titles::realm_capital_town(world, employer);
            let still_at_war = world.active_wars.iter().any(|w| w.involves(employer));
            if !still_at_war {
                world.camps[c_idx].hired_by = None;
                world.camps[c_idx].active_contract = None;
                world.camps[c_idx].unpaid_seasons = 0;
                continue;
            }
            let wage = 18u32;
            let paid = cap.is_some_and(|cid| {
                if let Some(tw) = world.town_mut(cid) {
                    if tw.treasury >= wage {
                        tw.treasury -= wage;
                        world.economy_ledger.total_wages_paid =
                            world.economy_ledger.total_wages_paid.saturating_add(wage as u64);
                        return true;
                    }
                }
                false
            });
            if paid {
                world.camps[c_idx].treasury = world.camps[c_idx].treasury.saturating_add(wage);
                world.camps[c_idx].unpaid_seasons = 0;
            } else {
                world.camps[c_idx].unpaid_seasons =
                    world.camps[c_idx].unpaid_seasons.saturating_add(1);
                if world.camps[c_idx].unpaid_seasons >= 2 {
                    // Mercenary Mutiny (and potential defection to a solvent opposing belligerent)!
                    let cname = world.camps[c_idx].name.clone();
                    let leader = world.camps[c_idx].leader_id;
                    let opposing = world
                        .active_wars
                        .iter()
                        .find(|w| w.involves(employer))
                        .and_then(|w| {
                            let opp = if w.is_attacker_side(employer) {
                                w.defenders.first().copied()
                            } else {
                                w.attackers.first().copied()
                            }?;
                            let opp_solvent = crate::titles::realm_capital_town(world, opp)
                                .and_then(|oc| world.town(oc))
                                .is_some_and(|tw| tw.treasury >= 50);
                            if opp_solvent {
                                Some((opp, w.id))
                            } else {
                                None
                            }
                        });
                    // Pull mutinying mercenaries directly out of the unpaid employer's active armies!
                    let deserters = world.camps[c_idx].members.clone();
                    let camp_tile = world.camps[c_idx].tile;
                    let camp_id = world.camps[c_idx].id;
                    let mut emptied_armies: Vec<crate::id::ArmyId> = Vec::new();
                    let army_start = world.first_active_army.min(world.armies.len());
                    for ai in army_start..world.armies.len() {
                        if !world.armies[ai].active || world.armies[ai].realm_id != employer {
                            continue;
                        }
                        let before_len = world.armies[ai].soldiers.len();
                        world.armies[ai].soldiers.retain(|pid| !deserters.contains(pid));
                        if world.armies[ai].soldiers.len() != before_len {
                            if world.armies[ai]
                                .commander
                                .is_some_and(|c| deserters.contains(&c))
                            {
                                world.armies[ai].commander =
                                    world.armies[ai].soldiers.first().copied();
                            }
                            let remaining_soldiers = world.armies[ai].soldiers.clone();
                            let new_comp =
                                crate::war::compute_army_composition(world, &remaining_soldiers);
                            world.armies[ai].composition = new_comp;
                            if world.armies[ai].soldiers.is_empty() {
                                emptied_armies.push(world.armies[ai].id);
                            }
                        }
                    }
                    for aid in emptied_armies {
                        crate::war::disband_army(world, aid);
                    }
                    for &pid in &deserters {
                        let mut deserted = false;
                        if let Some(p) = world.person_mut(pid) {
                            if p.alive && matches!(p.activity, ActivityMode::InArmy { .. }) {
                                p.prev_tile = p.tile;
                                p.tile = camp_tile;
                                p.activity = ActivityMode::InFieldMission {
                                    mission: crate::types::FieldMission {
                                        kind: crate::types::FieldMissionKind::CampMarch(camp_id),
                                        origin_town: p.home_town,
                                        target_tile: camp_tile,
                                        rations_days: 20,
                                        camped_tonight: false,
                                        sponsor_id: None,
                                        returning_home: false,
                                        path: Vec::new(),
                                        discovered_towns: Vec::new(),
        pending_proposal: None,
        target_realm: None,
                                    },
                                };
                                deserted = true;
                            }
                        }
                        if deserted {
                            crate::travel::register_field_traveler(world, pid);
                        }
                    }

                    if let Some((opp_realm, wid)) = opposing {
                        world.camps[c_idx].hired_by = Some(opp_realm);
                        world.camps[c_idx].active_contract = Some(ContractKind::MilitaryHire(wid));
                    } else {
                        world.camps[c_idx].hired_by = None;
                        world.camps[c_idx].active_contract = None;
                    }
                    world.camps[c_idx].unpaid_seasons = 0;
                    world.counters.mercenary_mutinies =
                        world.counters.mercenary_mutinies.saturating_add(1);
                    if let Some(cid) = cap {
                        if let Some(tw) = world.town_mut(cid) {
                            tw.unrest = tw.unrest.saturating_add(18).min(100);
                            tw.garrison_strength = tw.garrison_strength.saturating_sub(4);
                        }
                        let tname = world.town(cid).map(|t| t.name.clone()).unwrap_or_default();
                        let tile = world.town(cid).map(|t| t.center);
                        let detail = if opposing.is_some() {
                            "Unpaid sellswords mutinied and defected to the enemy banner."
                        } else {
                            "Crown treasury failed to pay mercenary upkeep for two seasons."
                        };
                        crate::chronicle::log_chronicle(
                            world,
                            ChronicleCategory::War,
                            true,
                            format!("{} mutinied over unpaid wages in {}!", cname, tname),
                            detail.to_string(),
                            Some(cid),
                            tile,
                            vec![leader],
                            None,
                        );
                    }
                }
            }
        } else if let Some(war) = world.active_wars.first() {
            // Seek military hire from a solvent warring realm
            let candidate_employer = war
                .attackers
                .first()
                .copied()
                .or_else(|| war.defenders.first().copied());
            if let Some(emp) = candidate_employer {
                let solvent = crate::titles::realm_capital_town(world, emp)
                    .and_then(|cid| world.town(cid))
                    .is_some_and(|tw| tw.treasury >= 60);
                if solvent {
                    let wid = war.id;
                    world.camps[c_idx].hired_by = Some(emp);
                    world.camps[c_idx].active_contract = Some(ContractKind::MilitaryHire(wid));
                }
            }
        }
    }

    // 3. Automatic Realm Bounty Hunts (`B-3`): wealthy OutlawBands (>= 80g plunder) trigger watch/bounty crackdowns!
    let camp_start_b = world.first_active_camp.min(world.camps.len());
    let rich_outlaws: Vec<_> = world.camps[camp_start_b..]
        .iter()
        .enumerate()
        .filter(|(_, c)| c.active && c.kind == CampKind::OutlawBand && c.treasury >= 80)
        .map(|(off, c)| (camp_start_b + off, c.tile, c.treasury, c.name.clone(), c.leader_id))
        .collect();

    for (ci, c_tile, loot, cname, leader_id) in rich_outlaws {
        let hunter = world
            .towns
            .iter()
            .filter(|t| t.alive && t.under_siege.is_none() && t.garrison_strength >= 7)
            .min_by_key(|t| crate::travel::chebyshev_dist(t.center, c_tile))
            .map(|t| (t.id, t.name.clone(), crate::titles::top_liege(world, t.barony_title)));
        let Some((hunter_tid, hunter_name, hunter_realm)) = hunter else {
            continue;
        };
        if !world.rng.chance_pct(65) {
            continue;
        }
        // Recover 100% of stolen camp gold (50% to town treasury, 50% bounty split among local watchmen!)
        world.camps[ci].treasury = 0;
        world.camps[ci].active = false;
        let members = std::mem::take(&mut world.camps[ci].members);
        let town_cut = loot / 2;
        let bounty_pool = loot.saturating_sub(town_cut);
        if let Some(tw) = world.town_mut(hunter_tid) {
            tw.treasury = tw.treasury.saturating_add(town_cut);
        }
        let watchmen: Vec<PersonId> = world
            .town(hunter_tid)
            .map(|t| {
                t.residents
                    .iter()
                    .copied()
                    .filter(|&pid| {
                        world.person(pid).is_some_and(|p| {
                            p.alive
                                && (matches!(
                                    p.role,
                                    SocialRole::Commoner {
                                        work: crate::types::CommonerWork::Watchman
                                    }
                                ) || p.is_knight)
                        })
                    })
                    .take(4)
                    .collect()
            })
            .unwrap_or_default();
        if !watchmen.is_empty() && bounty_pool > 0 {
            let share = (bounty_pool / watchmen.len() as u32).max(1);
            let mut rem = bounty_pool;
            for &wid in &watchmen {
                let pay = share.min(rem);
                if let Some(wp) = world.person_mut(wid) {
                    wp.wealth = wp.wealth.saturating_add(pay);
                }
                rem = rem.saturating_sub(pay);
            }
            if rem > 0 {
                if let Some(tw) = world.town_mut(hunter_tid) {
                    tw.treasury = tw.treasury.saturating_add(rem);
                }
            }
            // Dispatch physical Watchman/Knight bounty patrol toward the outlaw camp site!
            for &wid in watchmen.iter().take(2) {
                let can_dispatch = Some(wid) != world.inhabited_person
                    && !crate::titles::is_sitting_ruler(world, wid)
                    && world.person(wid).is_some_and(|p| {
                        p.alive && !p.occupation_locked && matches!(p.activity, ActivityMode::InTown { .. })
                    });
                if can_dispatch {
                    let _ = crate::travel::start_field_mission(
                        world,
                        wid,
                        crate::types::FieldMissionKind::LandExplore,
                        hunter_tid,
                        c_tile,
                        None,
                    );
                }
            }
        } else if bounty_pool > 0 {
            if let Some(tw) = world.town_mut(hunter_tid) {
                tw.treasury = tw.treasury.saturating_add(bounty_pool);
            }
        }

        // Kill or imprison outlaw leader & scatter survivors
        let fragile = crate::people::is_town_fragile(world, hunter_tid);
        for pid in members {
            if pid == leader_id && !fragile && Some(pid) != world.inhabited_person && world.rng.chance_pct(55) {
                crate::people::on_person_died(world, pid, crate::types::DeathCause::Battle);
            } else if world.person(pid).is_some_and(|p| p.alive) {
                let _ = crate::people::imprison_person(world, pid, hunter_tid, hunter_realm, 35);
            }
        }

        world.push_visual_scene(VisualScene {
            kind: VisualSceneKind::FieldClash,
            tile: c_tile,
            secondary_tile: None,
            realm_color: 2,
            participants: vec![leader_id],
            ttl_subticks: 4,
            label: format!("Bandit bounty raid cleared {}", cname),
        });
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::War,
            false,
            format!("Bounty hunters of {} wiped out {} (recovered {}g)", hunter_name, cname, loot),
            "Notorious bandit plunder drew a crown bounty, restoring stolen gold to the town and watch.".to_string(),
            Some(hunter_tid),
            Some(c_tile),
            vec![leader_id],
            None,
        );
    }
}

/// Graduated Criminal Justice (`B-4`): AI rulers arrest exposed capital criminals and sentence
/// prisoners by crime severity + ruler traits (Execution for murder/treason in established towns,
/// fines/banishment for embezzlement & minor offenses).
fn step_criminal_justice(world: &mut SimWorld) {
    let today = world.clock.total_days;

    // 1. Arrest exposed murderers & treasonous conspirators walking free in AI realms
    let exposed_capital: Vec<(PersonId, crate::types::SecretKind)> = world
        .secrets
        .iter()
        .filter(|s| {
            s.exposed
                && matches!(
                    s.kind,
                    crate::types::SecretKind::Murderer
                        | crate::types::SecretKind::TreasonousConspirator
                )
        })
        .map(|s| (s.owner_id, s.kind))
        .collect();
    for (culprit, _) in exposed_capital {
        if world.inhabited_person == Some(culprit)
            || crate::titles::is_sitting_ruler(world, culprit)
            || !world
                .person(culprit)
                .is_some_and(|p| p.alive && matches!(p.activity, ActivityMode::InTown { .. }))
        {
            continue;
        }
        let Some(ht) = world.person(culprit).map(|p| p.home_town) else {
            continue;
        };
        let Some(top) = crate::titles::town_top_realm(world, ht) else {
            continue;
        };
        let ruler_is_player = world
            .title(top)
            .and_then(|t| t.holder)
            .is_some_and(|h| world.inhabited_person == Some(h));
        if !ruler_is_player && world.rng.chance_pct(40) {
            let _ = crate::people::imprison_person(world, culprit, ht, top, 80);
        }
    }

    // 2. Sentence imprisoned criminals held >= 1 season by AI rulers
    let p_start = world.first_alive_person.min(world.people.len());
    let prisoners: Vec<(PersonId, TownId, TitleId, bool)> = world.people[p_start..]
        .iter()
        .filter_map(|p| {
            if !p.alive || world.inhabited_person == Some(p.id) {
                return None;
            }
            if let ActivityMode::Imprisoned {
                captor_town,
                captor_realm,
                since_day,
                ..
            } = p.activity
            {
                if today >= since_day.saturating_add(8) {
                    return Some((p.id, captor_town, captor_realm, p.traitor_revocation_cause));
                }
            }
            None
        })
        .collect();

    for (pid, cap_town, cap_realm, is_traitor) in prisoners {
        let Some(ruler_id) = world.title(cap_realm).and_then(|t| t.holder) else {
            continue;
        };
        if world.inhabited_person == Some(ruler_id) || ruler_id == pid {
            continue;
        }
        let capital_crime = is_traitor
            || world.secrets.iter().any(|s| {
                s.exposed
                    && s.owner_id == pid
                    && matches!(
                        s.kind,
                        crate::types::SecretKind::Murderer
                            | crate::types::SecretKind::TreasonousConspirator
                    )
            });
        let moderate_crime = world.secrets.iter().any(|s| {
            s.exposed
                && s.owner_id == pid
                && matches!(s.kind, crate::types::SecretKind::Embezzler)
        });
        if !capital_crime && !moderate_crime {
            continue;
        }

        let compassionate = world
            .person(ruler_id)
            .is_some_and(|r| r.traits.contains(&Trait::Compassionate) || r.mind.compassionate_vs_cruel > 35);
        let harsh = world.person(ruler_id).is_some_and(|r| {
            r.traits.contains(&Trait::Cruel)
                || r.traits.contains(&Trait::Wrathful)
                || r.traits.contains(&Trait::Just)
        });

        let rname = world.full_name(ruler_id);
        let vname = world.full_name(pid);
        let tname = world.town(cap_town).map(|t| t.name.clone()).unwrap_or_default();
        let tile = world.town(cap_town).map(|t| t.center);

        if capital_crime {
            let fragile = crate::people::is_town_fragile(world, cap_town);
            if !fragile && (harsh || !compassionate) && world.rng.chance_pct(55) {
                // Execute capital criminal!
                let _ = crate::people::execute_or_exile_prisoner(world, ruler_id, pid);
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Politics,
                    true,
                    format!("{} executed {} in {} for capital crimes", rname, vname, tname),
                    "Sentenced to the block for exposed murder or treason.".to_string(),
                    Some(cap_town),
                    tile,
                    vec![ruler_id, pid],
                    None,
                );
            } else if world.rng.chance_pct(40) {
                crate::travel::banish_person(world, pid, cap_town);
            }
        } else if moderate_crime && world.rng.chance_pct(45) {
            // Conserved fine + release or banishment
            let fine = crate::economy::transfer_person_town_gold(world, pid, cap_town, 35, true);
            if harsh {
                crate::travel::banish_person(world, pid, cap_town);
            } else {
                crate::people::release_prisoner(world, pid);
            }
            if fine > 0 {
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Economy,
                    false,
                    format!("{} fined {} {}g in {} for embezzlement", rname, vname, fine, tname),
                    "Seized ill-gotten coin into the town treasury.".to_string(),
                    Some(cap_town),
                    tile,
                    vec![ruler_id, pid],
                    None,
                );
            }
        }
    }
}

#[cfg(test)]
mod wave4_camp_exclusion_tests {
    use super::*;
    use crate::types::{RoadTier, WallKind, WorldPreset, WorldRules, WorldSize};

    #[test]
    fn town_camp_exclusion_radius_respects_expanded_stone_walls() {
        let rules = WorldRules {
            map_size: WorldSize::Standard,
            wanderer_start: false,
            ..WorldRules::default()
        };
        let mut world = SimWorld::new_with_rules(683132, WorldPreset::TwinContinentsStrait, rules);

        let tid = world.towns.iter().find(|t| t.alive).unwrap().id;
        let center = world.town(tid).unwrap().center;

        // Unwalled town defaults to radius 6
        world.town_mut(tid).unwrap().wall_tiles.clear();
        assert_eq!(town_camp_exclusion_radius(world.town(tid).unwrap()), 6);

        // Expand a stone wall out to Chebyshev radius 10
        let wx = center.0.saturating_add(10).min(world.width - 1);
        let wy = center.1;
        let expected_r = wx.abs_diff(center.0).max(wy.abs_diff(center.1));
        world.town_mut(tid).unwrap().wall_tiles.extend([(wx, wy)]);

        let excl = town_camp_exclusion_radius(world.town(tid).unwrap());
        assert_eq!(excl, expected_r.saturating_add(2).max(6));

        // Any passable tile at distance 7..(excl - 1) must be rejected by is_valid_wilderness_camp_tile
        for d in 7..excl {
            let tx = center.0.saturating_add(d);
            if tx < world.width {
                assert!(
                    !is_valid_wilderness_camp_tile(&world, tx, center.1),
                    "Tile at dist {} must be excluded when wall exclusion radius is {}",
                    d,
                    excl
                );
            }
        }
    }

    #[test]
    fn wilderness_camp_finder_places_camps_outside_expanded_walls() {
        let rules = WorldRules {
            map_size: WorldSize::Standard,
            wanderer_start: false,
            ..WorldRules::default()
        };
        let mut world = SimWorld::new_with_rules(683132, WorldPreset::TwinContinentsStrait, rules);

        let tid = world.towns.iter().find(|t| t.alive).unwrap().id;
        let center = world.town(tid).unwrap().center;
        let wx = center.0.saturating_add(10).min(world.width - 1);
        world.town_mut(tid).unwrap().wall_tiles.extend([(wx, center.1)]);
        let excl = town_camp_exclusion_radius(world.town(tid).unwrap());

        if let Some((cx, cy)) = find_wilderness_offroad_camp_tile(&world, tid) {
            let dist = cx.abs_diff(center.0).max(cy.abs_diff(center.1));
            assert!(
                dist >= excl,
                "Camp placed at dist {} inside expanded wall exclusion radius {}",
                dist,
                excl
            );
            let tile = world.tile(cx, cy);
            assert_eq!(tile.road, RoadTier::None);
            assert!(tile.building.is_none());
            assert_eq!(tile.wall, WallKind::None);
            assert!(tile.site.is_none());
        }
    }

    #[test]
    fn break_betrothal_works_for_age15_cross_realm_and_removes_entry() {
        let rules = WorldRules {
            map_size: WorldSize::Standard,
            wanderer_start: false,
            ..WorldRules::default()
        };
        let mut world = SimWorld::new_with_rules(51717, WorldPreset::ThreeCrowns, rules);
        let living_towns: Vec<TownId> = world.towns.iter().filter(|t| t.alive).map(|t| t.id).collect();
        assert!(living_towns.len() >= 2);
        let p_a = world.town(living_towns[0]).unwrap().residents[0];
        let p_b = world.town(living_towns[1]).unwrap().residents[0];
        let bid = world.alloc_betrothal_id();
        world.betrothals.push(crate::types::Betrothal {
            id: bid,
            person_a: p_a,
            person_b: p_b,
            arranged_year: world.clock.year,
            pact_id: None,
        });
        if let Some(pa) = world.person_mut(p_a) {
            pa.age = 15;
            pa.spouse = None;
            pa.betrothal = Some(bid);
        }
        if let Some(pb) = world.person_mut(p_b) {
            pb.age = 15;
            pb.spouse = None;
            pb.betrothal = Some(bid);
        }
        assert!(world.execute(crate::types::PlayerCommand::Inhabit(p_a)).ok);
        let res = world.execute(crate::types::PlayerCommand::ExecuteInteraction {
            target: p_b,
            kind: crate::types::InteractionKind::BreakBetrothal,
            use_hook: None,
        });
        assert!(res.ok, "BreakBetrothal failed for age-15 betrothed youth: {}", res.message);
        assert!(
            !world.betrothals.iter().any(|b| b.id == bid),
            "BreakBetrothal must remove entry from world.betrothals"
        );
        assert_eq!(world.person(p_a).unwrap().betrothal, None);
        assert_eq!(world.person(p_b).unwrap().betrothal, None);
    }
}
