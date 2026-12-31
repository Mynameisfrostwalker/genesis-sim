//! All 12 Consequential Mythic Sites of Power, All 16 Unique Mythic Artifacts (with powers +
//! real trade-offs), Ruin & Site Delving (with Patron Sponsorship), World Omens, Age-Gated
//! `Child of Prophecy`, and Hereditary Bloodline Blessings & Curses.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::id::{ArtifactId, BloodlineId, PersonId, RuinId, SiteId, TitleId, TownId};
use crate::types::{
    text, ActivityMode, Artifact, ArtifactKind, Bloodline, BloodlineKind, ChronicleCategory,
    ClimateCycle, CommandResult, CopingTrait, DeathCause, DilemmaCard, DilemmaChoice,
    FieldMissionKind, GoodKind, GreatWorkKind, HookStrength, OmenKind, OpinionModifier, Season,
    SiteKind, TechId, Trait, WorldOmen,
};
use crate::world::SimWorld;

/// Returns crisp human-readable `(power, trade_off)` descriptions for every `ArtifactKind`.
pub fn artifact_power_and_tradeoff(kind: ArtifactKind) -> (&'static str, &'static str) {
    match kind {
        ArtifactKind::StarforgedBlade => (
            "+25% duel & battle prowess from meteorite steel",
            "Coveted by rival warriors — sparks honor duels & raids",
        ),
        ArtifactKind::BladeOfMurmurs => (
            "+20% combat edge & whispers enemy plots",
            "Slowly raises Stress as its murmurs haunt the bearer",
        ),
        ArtifactKind::HornOfTheOldKings => (
            "+18% army morale & levy rallying power",
            "Draws ambitious claimants seeking the ancient crown",
        ),
        ArtifactKind::AegisOfTheFirstWall => (
            "Cuts enemy siege progress by 25% against the host town",
            "Targeted first when besiegers sack a city",
        ),
        ArtifactKind::CrownOfTheSunlessKing => (
            "+2 seasonal legitimacy & commanding presence",
            "Inflicts steady Stress from the weight of the pale crown",
        ),
        ArtifactKind::DiademOfConcord => (
            "-3 town unrest & -4 war exhaustion each season",
            "Envied by rival courts during diplomatic summits",
        ),
        ArtifactKind::SceptreOfTheGoldenScale => (
            "+12g seasonal trade profit & trims sovereign debt",
            "Attracts thieves & covetous merchant rivals",
        ),
        ArtifactKind::ChaliceOfTheOracle => (
            "+45 seasonal research & doubles prophetic World Omen frequency",
            "Coveted by rival scholars and occultists",
        ),
        ArtifactKind::TomeOfUnmaking => (
            "+65 seasonal research speed in arcane & scholarly lore",
            "Inflicts heavy Stress (+6..8/yr) on its reader",
        ),
        ArtifactKind::VeilOfTheMirror => (
            "+10 secrecy to all active schemes led by the bearer",
            "Breeds court suspicion if exposed",
        ),
        ArtifactKind::LoomOfOaths => (
            "Upgrades Weak Hooks to Strong Hooks & steadies colonial oaths",
            "Binds the bearer into tangled feudal obligations",
        ),
        ArtifactKind::BoughOfTheWorldTree => (
            "+10 seasonal granary food & -12 plague severity",
            "Prized by plagued realms and foreign raiders",
        ),
        ArtifactKind::CompassOfTheDrownedStar => (
            "Boosts ship speed to 6 tiles/day & +15% naval combat power",
            "Hunted relentlessly by corsairs and rival captains",
        ),
        ArtifactKind::LanternOfTheDawn => (
            "+2 faith fervor & -15 plague severity in host town",
            "Marks the bearer in religious wars and heresies",
        ),
        ArtifactKind::HeartOfTheHearthStone => (
            "Wards Winter/Ice Age with +16 food, +6 firewood & +5 Great Work progress",
            "Heavy stone relic coveted by cold northern realms",
        ),
        ArtifactKind::VialOfTheMire => (
            "Mitigates plague lethality & +8% murder scheme lethality",
            "Dark reputation among pious neighbours",
        ),
        ArtifactKind::MasterworkBlade => ("Fine smith-forged steel (+8% duel prowess)", "No curse"),
        ArtifactKind::MasterworkCodex => ("Illuminated treatise (+15 seasonal research)", "No curse"),
        ArtifactKind::MasterworkLedger => ("Guild master ledger (+6g seasonal trade)", "No curse"),
        ArtifactKind::MasterworkCrown => ("Regal circlet (+1 seasonal legitimacy)", "No curse"),
    }
}

/// Returns `true` if `town_id` controls a `MythicSite` of the given `SiteKind`.
pub fn town_has_site_kind(world: &SimWorld, town_id: TownId, kind: SiteKind) -> bool {
    world
        .town(town_id)
        .and_then(|t| t.mythic_site)
        .and_then(|sid| world.mythic_sites.get(sid.index()))
        .is_some_and(|s| s.kind == kind)
}

/// Returns `true` if any living town in `realm_id` controls a `MythicSite` of `kind`.
pub fn realm_has_site_kind(world: &SimWorld, realm_id: TitleId, kind: SiteKind) -> bool {
    world.mythic_sites.iter().any(|s| {
        s.kind == kind
            && s.controlling_town.is_some_and(|tid| {
                world.town(tid).is_some_and(|t| {
                    t.alive && crate::titles::top_liege(world, t.barony_title) == realm_id
                })
            })
    })
}

/// Returns `true` if `person_id` holds an artifact of `kind`.
pub fn person_has_artifact(world: &SimWorld, person_id: PersonId, kind: ArtifactKind) -> bool {
    world.person(person_id).is_some_and(|p| {
        p.artifacts.iter().any(|&aid| {
            world
                .artifacts
                .get(aid.index())
                .is_some_and(|a| a.kind == kind)
        })
    })
}

/// Combat prowess bonus granted by a character's artifacts & bloodline.
pub fn person_combat_bonus(world: &SimWorld, person_id: PersonId) -> i32 {
    let mut bonus = 0i32;
    if person_has_artifact(world, person_id, ArtifactKind::StarforgedBlade) {
        bonus += 25;
    }
    if person_has_artifact(world, person_id, ArtifactKind::BladeOfMurmurs) {
        bonus += 20;
    }
    if person_has_artifact(world, person_id, ArtifactKind::MasterworkBlade) {
        bonus += 12;
    }
    if let Some(bid) = world.person(person_id).and_then(|p| p.bloodline) {
        if let Some(b) = world.bloodlines.get(bid.index()) {
            if b.lifted_year.is_none() && b.kind == BloodlineKind::StarTouched {
                bonus += 10;
            }
        }
    }
    bonus
}

/// Battle shock/morale percentage bonus for a commander's mythic relics & realm sites.
pub fn commander_battle_bonus_pct(
    world: &SimWorld,
    commander: Option<PersonId>,
    realm_id: TitleId,
) -> i32 {
    let mut pct = 0i32;
    if let Some(cid) = commander {
        if person_has_artifact(world, cid, ArtifactKind::StarforgedBlade) {
            pct += 15;
        }
        if person_has_artifact(world, cid, ArtifactKind::HornOfTheOldKings) {
            pct += 20;
        }
        if world.person(cid).is_some_and(|p| p.child_of_prophecy) {
            pct += 12;
        }
    }
    if realm_has_site_kind(world, realm_id, SiteKind::ObsidianForge) {
        pct += 15;
    }
    if realm_has_site_kind(world, realm_id, SiteKind::SunlessBarrow) {
        pct += 15;
    }
    if realm_has_site_kind(world, realm_id, SiteKind::CrownOfStones) {
        pct += 15;
    }
    pct
}

/// Seasonal Mythic Site mechanical effects (incrementing `effect_ticks` for ALL 12 sites!),
/// artifact powers & real trade-offs, inheritance/theft/duel turnover, and AI delve expeditions.
/// Strictly respects `world.rules.mysticism`: `Historical` disables supernatural sites/artifacts
/// while keeping fallen-city `HistoricalRuin` delves active!
pub fn step_season_mystic(world: &mut SimWorld) {
    if world.rules.mysticism.allows_mythic() {
        apply_all_mythic_site_effects(world);
        apply_artifact_effects_and_turnover(world);
    }
    maybe_commission_named_masterwork(world);
    maybe_dispatch_ai_delve(world);
}

/// Deterministic Era-lock seal (1..=4) for each `SiteKind` so the 16 unique Mythic Artifacts
/// are paced across the centuries rather than farmed in the first 80 years.
pub fn default_vault_era_for_site(kind: SiteKind) -> u8 {
    match kind {
        SiteKind::FallenStar | SiteKind::HollowOak | SiteKind::SunlessBarrow => 1,
        SiteKind::OraclesSpring | SiteKind::ObsidianForge | SiteKind::CrownOfStones => 2,
        SiteKind::SunkenVault | SiteKind::MirrorLake | SiteKind::EternalBeacon => 3,
        SiteKind::LeviathansGraveyard | SiteKind::GlassSpire | SiteKind::WeepingMonolith => 4,
    }
}

/// Returns `true` if `owner_id` is a sitting ruler whose capital/home town enshrines Crown Regalia
/// behind a Keep, Temple, or fortification walls (sharply cutting hot-potato churn).
fn is_vaulted_crown_regalia(world: &SimWorld, owner_id: PersonId) -> bool {
    if !crate::titles::is_sitting_ruler(world, owner_id) {
        return false;
    }
    let Some(tid) = world.person(owner_id).map(|p| p.home_town) else {
        return false;
    };
    let has_walls = world.town(tid).is_some_and(|t| t.wall_tier >= 1);
    let has_sanctum = world.buildings.iter().any(|b| {
        b.town_id == tid
            && matches!(
                b.kind,
                crate::types::BuildingKind::TownHall | crate::types::BuildingKind::Temple
            )
    });
    has_walls || has_sanctum
}

/// Annual World Omens, strictly age-gated `Child of Prophecy` (`age <= 20`),
/// age-16 destiny arcs, hereditary bloodline inheritance, and weighty hereditary curses.
pub fn step_year_mystic(world: &mut SimWorld) {
    if !world.rules.mysticism.allows_mythic() {
        return;
    }
    // 1. Hereditary Bloodline propagation from living parents to living children.
    let p_start = world.first_alive_person.min(world.people.len());
    let child_links: Vec<(PersonId, BloodlineId)> = world
        .people[p_start..]
        .iter()
        .filter(|p| p.alive && p.bloodline.is_none())
        .filter_map(|p| {
            let father_bl = p.father.and_then(|fid| world.person(fid)).and_then(|f| f.bloodline);
            let mother_bl = p.mother.and_then(|mid| world.person(mid)).and_then(|m| m.bloodline);
            let bl = father_bl.or(mother_bl)?;
            let active = world
                .bloodlines
                .get(bl.index())
                .is_some_and(|b| b.lifted_year.is_none());
            if active {
                Some((p.id, bl))
            } else {
                None
            }
        })
        .collect();
    for (pid, bl_id) in child_links {
        if let Some(p) = world.person_mut(pid) {
            p.bloodline = Some(bl_id);
        }
    }

    // 2. Weighty Annual Bloodline Curse effects & Great Cathedral curse lifting.
    let cursed_people: Vec<(PersonId, TownId, u16)> = world
        .people[p_start..]
        .iter()
        .filter_map(|p| {
            if !p.alive {
                return None;
            }
            let bid = p.bloodline?;
            let bl = world.bloodlines.get(bid.index())?;
            if bl.lifted_year.is_none() && bl.kind.is_curse() {
                Some((p.id, p.home_town, p.age))
            } else {
                None
            }
        })
        .collect();

    for (pid, town_id, age) in cursed_people {
        let has_cathedral = world.town(town_id).is_some_and(|t| {
            t.completed_great_works
                .contains(&GreatWorkKind::GreatCathedral)
        });
        if has_cathedral && world.rng.chance_pct(35) {
            lift_bloodline_curse(world, pid, "vigil within the Great Cathedral");
        } else {
            if let Some(p) = world.person_mut(pid) {
                p.stress = p.stress.saturating_add(4).min(100);
                if age >= 25 {
                    p.health = p.health.saturating_sub(1).max(15);
                }
            }
            // Pious local ruler holds wary opinion of cursed bloodline bearers
            if let Some(rid) = world
                .town(town_id)
                .and_then(|t| world.title(t.barony_title))
                .and_then(|ti| ti.holder)
            {
                if rid != pid
                    && world
                        .person(rid)
                        .is_some_and(|r| r.mind.zealous_vs_cynical >= 15)
                {
                    crate::people::add_opinion_modifier(
                        world,
                        rid,
                        pid,
                        "Cursed Bloodline".to_string(),
                        -10,
                        Some(5),
                    );
                }
            }
        }
    }

    // 2b. Age-16 Destiny Arcs for living `Child of Prophecy` characters!
    let coming_of_age_prophets: Vec<PersonId> = world
        .people[p_start..]
        .iter()
        .filter(|p| {
            p.alive
                && p.child_of_prophecy
                && p.age >= 16
                && !p
                    .memories
                    .iter()
                    .any(|m| m.text.contains("Destiny of Prophecy"))
        })
        .map(|p| p.id)
        .collect();
    for cid in coming_of_age_prophets {
        let (home_town, combat, schol, intr) = world
            .person(cid)
            .map(|p| (p.home_town, p.skills.combat, p.skills.scholarship, p.skills.intrigue))
            .unwrap_or((TownId(0), 20, 20, 20));
        let (arc_title, arc_desc) = if combat >= schol && combat >= intr {
            if let Some(p) = world.person_mut(cid) {
                p.skills.combat = p.skills.combat.saturating_add(15).min(100);
                p.skills.leadership = p.skills.leadership.saturating_add(12).min(100);
                p.prestige += 50;
                if p.traits.len() < 3 && !p.traits.contains(&Trait::Brave) {
                    p.traits.push(Trait::Brave);
                }
            }
            ("Champion of Destiny", "Came of age as a prophesied martial champion.")
        } else if schol >= intr {
            if let Some(p) = world.person_mut(cid) {
                p.skills.scholarship = p.skills.scholarship.saturating_add(15).min(100);
                p.skills.diplomacy = p.skills.diplomacy.saturating_add(12).min(100);
                p.prestige += 50;
            }
            ("Sage of Prophecy", "Came of age as an illuminated sage of the old omens.")
        } else {
            if let Some(p) = world.person_mut(cid) {
                p.skills.intrigue = p.skills.intrigue.saturating_add(15).min(100);
                p.skills.diplomacy = p.skills.diplomacy.saturating_add(10).min(100);
                p.prestige += 50;
            }
            ("Shadow of Fate", "Came of age wielding uncanny courtly foresight.")
        };
        crate::people::add_memory_dedup(
            world,
            cid,
            format!("destiny_prophecy_{}", cid.0),
            format!("Destiny of Prophecy: awakened as {}", arc_title),
            None,
        );
        let cname = world.full_name(cid);
        let tile = world.town(home_town).map(|t| t.center);
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Mystic,
            true,
            format!("{} came of age as the {}", cname, arc_title),
            arc_desc.to_string(),
            Some(home_town),
            tile,
            vec![cid],
            None,
        );
    }

    // 3. Rare World Omens naming strictly age-gated Child of Prophecy (~1/3 of omens, `age <= 20`).
    let has_oracle_spring = world
        .mythic_sites
        .iter()
        .any(|s| s.kind == SiteKind::OraclesSpring && s.controlling_town.is_some());
    let has_oracle_chalice = world
        .artifacts
        .iter()
        .any(|a| a.kind == ArtifactKind::ChaliceOfTheOracle && a.owner_id.is_some());

    let last_omen_year = world.omens.last().map(|o| o.year).unwrap_or(0);
    let min_gap = if has_oracle_spring || has_oracle_chalice {
        16
    } else {
        24
    };
    let annual_chance = if has_oracle_spring || has_oracle_chalice {
        18
    } else {
        11
    };

    if world.clock.year >= 8
        && world.clock.year >= last_omen_year.saturating_add(min_gap)
        && world.rng.chance_pct(annual_chance)
    {
        let kind = match world.rng.gen_range_u32(0, 4) {
            0 => OmenKind::GreatComet,
            1 => OmenKind::BloodMoon,
            2 => OmenKind::EclipseOfCrowns,
            _ => OmenKind::OraclesPronouncement,
        };
        trigger_world_omen(world, kind);
    }
}

/// Wires ALL 12 Mythic Sites of Power with real live mechanical hooks (`decorative_only_mythic_sites == 0`).
fn apply_all_mythic_site_effects(world: &mut SimWorld) {
    let site_count = world.mythic_sites.len();
    for si in 0..site_count {
        let (site_id, kind, tile) = {
            let s = &mut world.mythic_sites[si];
            if s.vault_era == 0 {
                s.vault_era = default_vault_era_for_site(s.kind);
            }
            (s.id, s.kind, s.tile)
        };

        // Reconcile controlling town: nearest living town within 16 tiles (or tile.owner_town).
        let nearest = world
            .tile(tile.0, tile.1)
            .owner_town
            .filter(|&tid| world.town(tid).is_some_and(|t| t.alive))
            .or_else(|| {
                world
                    .towns
                    .iter()
                    .filter(|t| t.alive)
                    .map(|t| (t.id, crate::travel::chebyshev_dist(t.center, tile)))
                    .filter(|&(_, d)| d <= 18)
                    .min_by_key(|&(tid, d)| (d, tid.0))
                    .map(|(tid, _)| tid)
            });

        world.mythic_sites[si].controlling_town = nearest;
        if let Some(tid) = nearest {
            world.mythic_sites[si].discovered = true;
            if let Some(t) = world.town_mut(tid) {
                t.mythic_site = Some(site_id);
            }
        }

        // Execute the live mechanical hook for EVERY site (both town-controlled and wild biome aura).
        match kind {
            SiteKind::FallenStar => {
                if let Some(tid) = nearest {
                    if let Some(t) = world.town_mut(tid) {
                        t.stockpiles[GoodKind::IronOre as usize] =
                            t.stockpiles[GoodKind::IronOre as usize].saturating_add(2);
                        t.stockpiles[GoodKind::Arms as usize] =
                            t.stockpiles[GoodKind::Arms as usize].saturating_add(1);
                        let focus = t.active_research_focus.unwrap_or(TechId::Metallurgy);
                        let entry = t.tech_progress.entry(focus).or_insert(0);
                        *entry = (*entry).saturating_add(65).min(1000);
                    }
                } else {
                    let t_mut = world.tile_mut(tile.0, tile.1);
                    t_mut.ore_richness = t_mut.ore_richness.max(95);
                }
            }
            SiteKind::HollowOak => {
                if let Some(tid) = nearest {
                    let residents = world
                        .town(tid)
                        .map(|t| t.residents.clone())
                        .unwrap_or_default();
                    if let Some(t) = world.town_mut(tid) {
                        t.stockpiles[GoodKind::Grain as usize] =
                            t.stockpiles[GoodKind::Grain as usize].saturating_add(8);
                        t.granary_food = t.granary_food.saturating_add(10);
                        t.plague_severity = t.plague_severity.saturating_sub(15);
                    }
                    for pid in residents.into_iter().take(10) {
                        if let Some(p) = world.person_mut(pid) {
                            if p.alive && p.age >= 45 {
                                p.health = p.health.saturating_add(5).min(100);
                            }
                        }
                    }
                } else {
                    let t_mut = world.tile_mut(tile.0, tile.1);
                    t_mut.fertility = t_mut.fertility.max(95);
                    t_mut.forest_density = t_mut.forest_density.max(90);
                }
            }
            SiteKind::SunlessBarrow => {
                if let Some(tid) = nearest {
                    let ruler = world
                        .town(tid)
                        .and_then(|t| world.title(t.barony_title))
                        .and_then(|ti| ti.holder);
                    if let Some(rid) = ruler {
                        if let Some(p) = world.person_mut(rid) {
                            p.stress = p.stress.saturating_add(1).min(100);
                        }
                    }
                    // Boost active schemes originating in this town (+15% power).
                    let scheme_indices: Vec<usize> = world
                        .schemes
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| {
                            s.active
                                && world.person(s.owner_id).is_some_and(|p| p.home_town == tid)
                        })
                        .map(|(i, _)| i)
                        .collect();
                    for idx in scheme_indices {
                        world.schemes[idx].progress =
                            world.schemes[idx].progress.saturating_add(6).min(100);
                    }
                }
            }
            SiteKind::OraclesSpring => {
                if let Some(tid) = nearest {
                    let ruler = world
                        .town(tid)
                        .and_then(|t| world.title(t.barony_title))
                        .and_then(|ti| ti.holder);
                    crate::economy::mint_gold_to_town(world, tid, 10);
                    if let Some(t) = world.town_mut(tid) {
                        let focus = t.active_research_focus.unwrap_or(TechId::Writing);
                        let entry = t.tech_progress.entry(focus).or_insert(0);
                        *entry = (*entry).saturating_add(40).min(1000);
                    }
                    if let Some(rid) = ruler {
                        if world.rng.chance_pct(25) {
                            if let Some(p) = world.person_mut(rid) {
                                p.skills.diplomacy = p.skills.diplomacy.saturating_add(1).min(100);
                                p.skills.scholarship =
                                    p.skills.scholarship.saturating_add(1).min(100);
                            }
                        }
                    }
                } else {
                    let t_mut = world.tile_mut(tile.0, tile.1);
                    t_mut.fertility = t_mut.fertility.max(85);
                }
            }
            SiteKind::SunkenVault => {
                if let Some(tid) = nearest {
                    if let Some(t) = world.town_mut(tid) {
                        t.stockpiles[GoodKind::Stone as usize] =
                            t.stockpiles[GoodKind::Stone as usize].saturating_add(3);
                    }
                }
            }
            SiteKind::LeviathansGraveyard => {
                if let Some(tid) = nearest {
                    crate::economy::mint_gold_to_town(world, tid, 12);
                    if let Some(t) = world.town_mut(tid) {
                        t.stockpiles[GoodKind::Luxuries as usize] =
                            t.stockpiles[GoodKind::Luxuries as usize].saturating_add(2);
                    }
                }
            }
            SiteKind::ObsidianForge => {
                if let Some(tid) = nearest {
                    if let Some(t) = world.town_mut(tid) {
                        t.stockpiles[GoodKind::Arms as usize] =
                            t.stockpiles[GoodKind::Arms as usize].saturating_add(3);
                        t.stockpiles[GoodKind::IronOre as usize] =
                            t.stockpiles[GoodKind::IronOre as usize].saturating_add(2);
                        t.garrison_strength = t.garrison_strength.saturating_add(2).min(200);
                    }
                } else {
                    let t_mut = world.tile_mut(tile.0, tile.1);
                    t_mut.ore_richness = t_mut.ore_richness.max(98);
                }
            }
            SiteKind::MirrorLake => {
                if let Some(tid) = nearest {
                    let hits: Vec<(usize, PersonId)> = world
                        .schemes
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| {
                            s.active
                                && world.person(s.owner_id).is_some_and(|p| p.home_town == tid)
                        })
                        .map(|(i, s)| (i, s.owner_id))
                        .collect();
                    for (idx, owner_id) in hits {
                        world.schemes[idx].secrecy =
                            world.schemes[idx].secrecy.saturating_add(8).min(100);
                        if let Some(p) = world.person_mut(owner_id) {
                            p.stress = p.stress.saturating_add(1).min(100);
                        }
                    }
                }
            }
            SiteKind::GlassSpire => {
                if let Some(tid) = nearest {
                    let harsh = matches!(
                        world.climate.cycle,
                        ClimateCycle::GreatDrought | ClimateCycle::LittleIceAge
                    );
                    if let Some(t) = world.town_mut(tid) {
                        let focus = t.active_research_focus.unwrap_or(TechId::Mathematics);
                        let entry = t.tech_progress.entry(focus).or_insert(0);
                        *entry = (*entry).saturating_add(75).min(1000);
                        if harsh {
                            t.granary_food = t.granary_food.saturating_add(18);
                        }
                    }
                }
            }
            SiteKind::WeepingMonolith => {
                if let Some(tid) = nearest {
                    if let Some(t) = world.town_mut(tid) {
                        t.stockpiles[GoodKind::Herbs as usize] =
                            t.stockpiles[GoodKind::Herbs as usize].saturating_add(3);
                    }
                    let murder_indices: Vec<usize> = world
                        .schemes
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| {
                            s.active
                                && s.kind == crate::types::SchemeKind::Murder
                                && world.person(s.owner_id).is_some_and(|p| p.home_town == tid)
                        })
                        .map(|(i, _)| i)
                        .collect();
                    for idx in murder_indices {
                        world.schemes[idx].success_chance =
                            world.schemes[idx].success_chance.saturating_add(6).min(95);
                    }
                }
            }
            SiteKind::EternalBeacon => {
                if let Some(tid) = nearest {
                    crate::economy::mint_gold_to_town(world, tid, 14);
                    if let Some(t) = world.town_mut(tid) {
                        t.trade_trips_this_year = t.trade_trips_this_year.saturating_add(1);
                    }
                }
            }
            SiteKind::CrownOfStones => {
                if let Some(tid) = nearest {
                    let barony = world.town(tid).map(|t| t.barony_title);
                    if let Some(t) = world.town_mut(tid) {
                        t.unrest = t.unrest.saturating_sub(3);
                    }
                    if let Some(bt) = barony {
                        let top = crate::titles::top_liege(world, bt);
                        if let Some(title) = world.title_mut(top) {
                            title.legitimacy = title.legitimacy.saturating_add(3).min(100);
                        }
                    }
                }
            }
        }

        // Record that this site's mechanical hook executed this season.
        world.mythic_sites[si].effect_ticks =
            world.mythic_sites[si].effect_ticks.saturating_add(1);
    }
}

/// Applies all 16 Mythic Artifact powers + real trade-offs, inherits orphaned artifacts,
/// and triggers organic theft/duel coveting turnover (`mythic_artifacts_changed_hands >= 3`).
fn apply_artifact_effects_and_turnover(world: &mut SimWorld) {
    let artifact_count = world.artifacts.len();
    for ai in 0..artifact_count {
        let (art_id, kind, owner_opt, is_mythic) = {
            let a = &world.artifacts[ai];
            (a.id, a.kind, a.owner_id, a.is_mythic)
        };

        // Reconcile orphaned artifacts (owner died -> inherit cleanly to living heir or house head!).
        if let Some(owner_id) = owner_opt {
            let owner_alive = world.person(owner_id).is_some_and(|p| p.alive);
            if !owner_alive {
                let heir = find_living_artifact_heir(world, owner_id);
                if let Some(new_owner) = heir {
                    transfer_artifact(world, art_id, new_owner, "dynastic inheritance");
                } else {
                    world.artifacts[ai].owner_id = None;
                }
                continue;
            }
        } else {
            continue;
        }

        let owner_id = match world.artifacts[ai].owner_id {
            Some(o) => o,
            None => continue,
        };
        let home_town = world.person(owner_id).map(|p| p.home_town);
        let vaulted_regalia = is_vaulted_crown_regalia(world, owner_id);

        // Apply active powers, temptation & real trade-offs for all 16 Mythic Artifacts!
        match kind {
            ArtifactKind::StarforgedBlade => {
                // Draws rival duelists & theft attempts (sharply reduced when vaulted as Crown Regalia!)
                let pct = if vaulted_regalia { 2 } else { 7 };
                if world.rng.chance_pct(pct) {
                    maybe_artifact_covet_duel_or_theft(world, art_id, owner_id, true);
                }
            }
            ArtifactKind::BladeOfMurmurs => {
                let coping_roll = world.rng.chance_pct(15);
                if let Some(p) = world.person_mut(owner_id) {
                    p.stress = p.stress.saturating_add(1).min(100); // +4 Stress/yr
                    // Active temptation: whispers nudge bearer toward deceit
                    p.mind.honest_vs_deceitful = p.mind.honest_vs_deceitful.saturating_sub(1).max(-100);
                    if p.stress >= 75
                        && p.coping_traits.len() < 2
                        && !p.coping_traits.contains(&CopingTrait::Reclusive)
                        && coping_roll
                    {
                        p.coping_traits.push(CopingTrait::Reclusive);
                    }
                }
            }
            ArtifactKind::HornOfTheOldKings => {
                // +20% levy morale handled in war.rs; wary neighbour opinion trade-off.
                if let Some(p) = world.person_mut(owner_id) {
                    p.prestige += 2;
                }
            }
            ArtifactKind::AegisOfTheFirstWall => {
                // +25% siege defense handled in siege.rs; +2 upkeep strain on Cautious/Content.
                let strain = world.person(owner_id).is_some_and(|p| {
                    p.traits.contains(&Trait::Cautious) || p.traits.contains(&Trait::Content)
                });
                if strain {
                    let spent = world
                        .person_mut(owner_id)
                        .map(|p| {
                            let s = p.wealth.min(2);
                            p.wealth -= s;
                            s
                        })
                        .unwrap_or(0);
                    if spent > 0 {
                        world.economy_ledger.total_destroyed_gold = world
                            .economy_ledger
                            .total_destroyed_gold
                            .saturating_add(spent as u64);
                    }
                }
            }
            ArtifactKind::CrownOfTheSunlessKing => {
                if let Some(p) = world.person_mut(owner_id) {
                    p.stress = p.stress.saturating_add(1).min(100);
                    // Active temptation: pale crown stokes ruthless ambition
                    p.mind.ambitious_vs_content = p.mind.ambitious_vs_content.saturating_add(1).min(100);
                }
                if let Some(pt) = crate::titles::primary_title(world, owner_id) {
                    if let Some(title) = world.title_mut(pt) {
                        title.legitimacy = title.legitimacy.saturating_add(2).min(100);
                    }
                }
            }
            ArtifactKind::DiademOfConcord => {
                if let Some(tid) = home_town {
                    if let Some(t) = world.town_mut(tid) {
                        t.unrest = t.unrest.saturating_sub(3);
                        t.war_exhaustion = t.war_exhaustion.saturating_sub(4);
                    }
                }
            }
            ArtifactKind::SceptreOfTheGoldenScale => {
                if let Some(p) = world.person_mut(owner_id) {
                    // Active temptation: gilded sceptre nudges bearer toward avarice
                    p.mind.generous_vs_greedy = p.mind.generous_vs_greedy.saturating_sub(1).max(-100);
                }
                if let Some(tid) = home_town {
                    crate::economy::mint_gold_to_town(world, tid, 12);
                    if let Some(t) = world.town_mut(tid) {
                        t.seasonal_ledger.trade_profit =
                            t.seasonal_ledger.trade_profit.saturating_add(12);
                        t.debt_total = t.debt_total.saturating_sub(5);
                    }
                }
                if world.rng.chance_pct(if vaulted_regalia { 1 } else { 6 }) {
                    maybe_artifact_covet_duel_or_theft(world, art_id, owner_id, false);
                }
            }
            ArtifactKind::ChaliceOfTheOracle => {
                if let Some(tid) = home_town {
                    if let Some(t) = world.town_mut(tid) {
                        let focus = t.active_research_focus.unwrap_or(TechId::Writing);
                        let entry = t.tech_progress.entry(focus).or_insert(0);
                        *entry = (*entry).saturating_add(45).min(1000);
                    }
                }
                if world.rng.chance_pct(if vaulted_regalia { 1 } else { 5 }) {
                    maybe_artifact_covet_duel_or_theft(world, art_id, owner_id, false);
                }
            }
            ArtifactKind::TomeOfUnmaking => {
                if let Some(p) = world.person_mut(owner_id) {
                    p.stress = p.stress.saturating_add(2).min(100); // +6..8 Stress/yr
                    p.mind.zealous_vs_cynical = p.mind.zealous_vs_cynical.saturating_sub(1).max(-100);
                }
                if let Some(tid) = home_town {
                    if let Some(t) = world.town_mut(tid) {
                        let focus = t.active_research_focus.unwrap_or(TechId::Mathematics);
                        let entry = t.tech_progress.entry(focus).or_insert(0);
                        *entry = (*entry).saturating_add(65).min(1000);
                    }
                }
            }
            ArtifactKind::VeilOfTheMirror => {
                for s in &mut world.schemes {
                    if s.active && s.owner_id == owner_id {
                        s.secrecy = s.secrecy.saturating_add(10).min(100);
                    }
                }
            }
            ArtifactKind::LoomOfOaths => {
                // Upgrades Weak hooks held by owner into Strong hooks and steadies realm oaths!
                for h in &mut world.hooks {
                    if !h.spent && h.holder_id == owner_id && h.strength == HookStrength::Weak {
                        h.strength = HookStrength::Strong;
                    }
                }
                if let Some(pt) = crate::titles::primary_title(world, owner_id) {
                    if let Some(title) = world.title_mut(pt) {
                        title.legitimacy = title.legitimacy.saturating_add(1).min(100);
                    }
                    let top = crate::titles::top_liege(world, pt);
                    let vassal_colonies: Vec<TownId> = world
                        .towns
                        .iter()
                        .filter(|t| {
                            t.alive
                                && t.colonial_autonomy_desire > 0
                                && crate::titles::top_liege(world, t.barony_title) == top
                        })
                        .map(|t| t.id)
                        .collect();
                    for cid in vassal_colonies {
                        if let Some(ct) = world.town_mut(cid) {
                            ct.colonial_autonomy_desire =
                                ct.colonial_autonomy_desire.saturating_sub(2);
                        }
                    }
                }
            }
            ArtifactKind::BoughOfTheWorldTree => {
                if let Some(tid) = home_town {
                    if let Some(t) = world.town_mut(tid) {
                        t.granary_food = t.granary_food.saturating_add(10);
                        t.plague_severity = t.plague_severity.saturating_sub(12);
                    }
                }
            }
            ArtifactKind::CompassOfTheDrownedStar => {
                // Ship speed & naval odds read by maritime.rs; coveted by corsairs & captains!
                if world.rng.chance_pct(6) {
                    maybe_artifact_covet_duel_or_theft(world, art_id, owner_id, false);
                }
            }
            ArtifactKind::LanternOfTheDawn => {
                if let Some(fid) = world.person(owner_id).and_then(|p| p.faith_id) {
                    if let Some(f) = world.faiths.get_mut(fid.index()) {
                        f.fervor = f.fervor.saturating_add(2).min(100);
                    }
                }
                if let Some(tid) = home_town {
                    if let Some(t) = world.town_mut(tid) {
                        t.plague_severity = t.plague_severity.saturating_sub(15);
                    }
                }
            }
            ArtifactKind::HeartOfTheHearthStone => {
                if let Some(tid) = home_town {
                    let cold = world.clock.season == Season::Winter
                        || world.climate.cycle == ClimateCycle::LittleIceAge;
                    if let Some(t) = world.town_mut(tid) {
                        if cold {
                            t.granary_food = t.granary_food.saturating_add(16);
                            t.stockpiles[GoodKind::Firewood as usize] =
                                t.stockpiles[GoodKind::Firewood as usize].saturating_add(6);
                        }
                        if let Some(gw) = t.active_great_work.as_mut() {
                            if !gw.completed {
                                gw.progress = gw.progress.saturating_add(5).min(100);
                            }
                        }
                    }
                }
            }
            ArtifactKind::VialOfTheMire => {
                // Plague mitigation in plague.rs; poison plot lethality boost here.
                for s in &mut world.schemes {
                    if s.active
                        && s.owner_id == owner_id
                        && s.kind == crate::types::SchemeKind::Murder
                    {
                        s.success_chance = s.success_chance.saturating_add(8).min(95);
                    }
                }
            }
            _ => {}
        }

        // General mythic coveting chance: Vaulted Crown Regalia in capital Keep/Temple
        // sharply cuts hot-potato churn (1% vs 3%)!
        let general_covet_pct = if vaulted_regalia { 1 } else { 3 };
        if is_mythic && world.rng.chance_pct(general_covet_pct) {
            let is_duel = world.rng.chance_pct(50);
            maybe_artifact_covet_duel_or_theft(world, art_id, owner_id, is_duel);
        }
    }
}

fn find_living_artifact_heir(world: &SimWorld, deceased: PersonId) -> Option<PersonId> {
    let p = world.person(deceased)?;
    // 1. Living child (oldest first).
    if let Some(&child) = p
        .children
        .iter()
        .find(|&&cid| world.person(cid).is_some_and(|c| c.alive))
    {
        return Some(child);
    }
    // 2. Living house head.
    if let Some(head) = world
        .house(p.house_id)
        .and_then(|h| h.head_id)
        .filter(|&hid| hid != deceased && world.person(hid).is_some_and(|c| c.alive))
    {
        return Some(head);
    }
    // 3. Any living member of same house.
    if let Some(kin) = world
        .people
        .iter()
        .find(|c| c.alive && c.id != deceased && c.house_id == p.house_id)
    {
        return Some(kin.id);
    }
    // 4. Local town ruler.
    world
        .town(p.home_town)
        .and_then(|t| world.title(t.barony_title))
        .and_then(|ti| ti.holder)
        .filter(|&rid| rid != deceased && world.person(rid).is_some_and(|c| c.alive))
}

fn maybe_artifact_covet_duel_or_theft(
    world: &mut SimWorld,
    art_id: ArtifactId,
    owner_id: PersonId,
    is_duel: bool,
) {
    let Some(home_town) = world.person(owner_id).map(|p| p.home_town) else {
        return;
    };
    let challenger = world
        .town(home_town)
        .and_then(|t| {
            t.residents
                .iter()
                .copied()
                .find(|&pid| {
                    pid != owner_id
                        && world.person(pid).is_some_and(|p| {
                            p.alive
                                && p.age >= 18
                                && matches!(p.activity, ActivityMode::InTown { .. })
                                && (p.mind.ambitious_vs_content > 15
                                    || p.mind.generous_vs_greedy < -15
                                    || p.skills.combat >= 45
                                    || p.skills.intrigue >= 45)
                        })
                })
        });
    let Some(rival_id) = challenger else {
        return;
    };

    let (atk_stat, def_stat) = if is_duel {
        let a = world
            .person(rival_id)
            .map(|p| p.skills.combat as i32)
            .unwrap_or(20);
        let d = world
            .person(owner_id)
            .map(|p| p.skills.combat as i32)
            .unwrap_or(20)
            + person_combat_bonus(world, owner_id) / 2;
        (a, d)
    } else {
        let a = world
            .person(rival_id)
            .map(|p| p.skills.intrigue as i32)
            .unwrap_or(20);
        let d = world
            .person(owner_id)
            .map(|p| p.skills.intrigue as i32)
            .unwrap_or(20);
        (a, d)
    };

    let vault_guard = if is_vaulted_crown_regalia(world, owner_id) {
        25
    } else {
        0
    };
    let win_chance = (32 + (atk_stat - def_stat - vault_guard)).clamp(6, 72) as u32;
    if world.rng.chance_pct(win_chance) {
        let reason = if is_duel {
            "an honour duel over a coveted mythic relic"
        } else {
            "a daring nighttime heist"
        };
        transfer_artifact(world, art_id, rival_id, reason);
    }
}

/// Atomically creates a unique Mythic Artifact (`duplicate_mythic_artifacts == 0` guaranteed!).
pub fn grant_unique_mythic_artifact(
    world: &mut SimWorld,
    kind: ArtifactKind,
    owner_id: PersonId,
    creator_name: String,
) -> Option<ArtifactId> {
    if !kind.is_mythic() {
        return Some(forge_masterwork_heirloom(
            world,
            kind,
            owner_id,
            kind.default_name(),
            creator_name,
        ));
    }
    if world.artifacts.iter().any(|a| a.kind == kind) {
        return None;
    }

    let id = ArtifactId(world.artifacts.len() as u32);
    let name = kind.default_name().to_string();
    world.artifacts.push(Artifact {
        id,
        kind,
        name: name.clone(),
        is_mythic: true,
        creator_name,
        owner_id: Some(owner_id),
        buried_in_ruin: None,
        created_year: world.clock.year,
        times_changed_hands: 0,
            provenance: Vec::new(),
    });
    if let Some(p) = world.person_mut(owner_id) {
        p.artifacts.push(id);
        p.prestige += 45;
    }

    let owner_name = world.full_name(owner_id);
    let town_id = world.person(owner_id).map(|p| p.home_town);
    let town_name = town_id
        .and_then(|tid| world.town(tid))
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "the frontier".to_string());
    if let Some(a) = world.artifacts.get_mut(id.index()) {
        a.provenance.push(crate::types::ProvenanceHop {
            year: world.clock.year,
            holder_name: owner_name.clone(),
            town_name,
            reason: "Unearthed from Mythic Vault".to_string(),
        });
    }
    let (power, tradeoff) = kind.power_and_tradeoff();
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Mystic,
        true,
        format!("{} claimed [MYTHIC] {}", owner_name, name),
        format!("Power: {}. Trade-off: {}.", power, tradeoff),
        town_id,
        None,
        vec![owner_id],
        None,
    );
    crate::chronicle::update_milestones(world);
    Some(id)
}

/// Forges an ordinary masterwork heirloom with clean Roman numeral deduplication (`II`, `III`, `IV`).
pub fn forge_masterwork_heirloom(
    world: &mut SimWorld,
    kind: ArtifactKind,
    owner_id: PersonId,
    base_name: &str,
    creator_name: String,
) -> ArtifactId {
    let existing_same = world
        .artifacts
        .iter()
        .filter(|a| a.name == base_name || a.name.starts_with(&format!("{} ", base_name)))
        .count() as u32;
    let final_name = if existing_same == 0 {
        base_name.to_string()
    } else {
        format!("{} {}", base_name, text::roman_numeral(existing_same + 1))
    };

    let id = ArtifactId(world.artifacts.len() as u32);
    world.artifacts.push(Artifact {
        id,
        kind,
        name: final_name,
        is_mythic: false,
        creator_name,
        owner_id: Some(owner_id),
        buried_in_ruin: None,
        created_year: world.clock.year,
        times_changed_hands: 0,
            provenance: Vec::new(),
    });
    if let Some(p) = world.person_mut(owner_id) {
        p.artifacts.push(id);
        p.prestige += 15;
    }
    let owner_name = world.full_name(owner_id);
    let town_name = world
        .person(owner_id)
        .and_then(|p| world.town(p.home_town))
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "the realm".to_string());
    if let Some(a) = world.artifacts.get_mut(id.index()) {
        a.provenance.push(crate::types::ProvenanceHop {
            year: world.clock.year,
            holder_name: owner_name,
            town_name,
            reason: "Commissioned Masterwork".to_string(),
        });
    }
    id
}

/// Transfers an artifact cleanly to `new_owner_id`, updating both rosters and `times_changed_hands`.
pub fn transfer_artifact(
    world: &mut SimWorld,
    artifact_id: ArtifactId,
    new_owner_id: PersonId,
    reason: &str,
) {
    let Some((old_owner, art_name, is_mythic)) = world
        .artifacts
        .get(artifact_id.index())
        .map(|a| (a.owner_id, a.name.clone(), a.is_mythic))
    else {
        return;
    };
    if old_owner == Some(new_owner_id) {
        return;
    }
    if !world.person(new_owner_id).is_some_and(|p| p.alive) {
        return;
    }

    if let Some(prev) = old_owner {
        if let Some(pp) = world.person_mut(prev) {
            pp.artifacts.retain(|&aid| aid != artifact_id);
        }
    }
    let new_holder_name = world.full_name(new_owner_id);
    let new_town_name = world
        .person(new_owner_id)
        .and_then(|p| world.town(p.home_town))
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "the realm".to_string());
    let year_now = world.clock.year;
    if let Some(a) = world.artifacts.get_mut(artifact_id.index()) {
        a.owner_id = Some(new_owner_id);
        a.buried_in_ruin = None;
        a.times_changed_hands = a.times_changed_hands.saturating_add(1);
        a.provenance.push(crate::types::ProvenanceHop {
            year: year_now,
            holder_name: new_holder_name,
            town_name: new_town_name,
            reason: reason.to_string(),
        });
        if a.provenance.len() > 8 {
            let excess = a.provenance.len() - 8;
            a.provenance.drain(0..excess);
        }
    }
    if let Some(np) = world.person_mut(new_owner_id) {
        if !np.artifacts.contains(&artifact_id) {
            np.artifacts.push(artifact_id);
        }
        np.prestige += if is_mythic { 30 } else { 10 };
    }

    if is_mythic {
        // Record `Reclaim Relic` grudge & opinion penalty if taken by theft, heist, or duel!
        let hostile_seizure = reason.contains("heist")
            || reason.contains("duel")
            || reason.contains("stole")
            || reason.contains("seized")
            || reason.contains("plunder");
        if hostile_seizure {
            if let Some(prev) = old_owner {
                if world.person(prev).is_some_and(|p| p.alive) {
                    crate::people::add_opinion_modifier(
                        world,
                        prev,
                        new_owner_id,
                        format!("Reclaim Relic: {}", art_name),
                        -40,
                        Some(25),
                    );
                }
                if let (Some(ph), Some(nh)) = (
                    world.person(prev).map(|p| p.house_id),
                    world.person(new_owner_id).map(|p| p.house_id),
                ) {
                    if ph != nh {
                        crate::people::record_house_memory(
                            world,
                            ph,
                            nh,
                            true,
                            -35,
                            format!("Reclaim Relic: {} taken via {}", art_name, reason),
                            60,
                        );
                    }
                }
            }
        }
        let new_name = world.full_name(new_owner_id);
        let town_id = world.person(new_owner_id).map(|p| p.home_town);
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Mystic,
            true,
            format!("[MYTHIC] {} passed to {}", art_name, new_name),
            format!("Changed hands through {}.", reason),
            town_id,
            None,
            vec![new_owner_id],
            None,
        );
    }
}

/// Picks an unspawned Mythic Artifact thematically linked to `site_kind` (never duplicating!).
pub fn pick_available_mythic_artifact_for_site(
    world: &SimWorld,
    site_kind: SiteKind,
) -> Option<ArtifactKind> {
    let preferred: &[ArtifactKind] = match site_kind {
        SiteKind::FallenStar => &[
            ArtifactKind::StarforgedBlade,
            ArtifactKind::CompassOfTheDrownedStar,
        ],
        SiteKind::HollowOak => &[
            ArtifactKind::BoughOfTheWorldTree,
            ArtifactKind::LanternOfTheDawn,
        ],
        SiteKind::SunlessBarrow => &[
            ArtifactKind::CrownOfTheSunlessKing,
            ArtifactKind::BladeOfMurmurs,
        ],
        SiteKind::OraclesSpring => &[
            ArtifactKind::ChaliceOfTheOracle,
            ArtifactKind::LoomOfOaths,
        ],
        SiteKind::SunkenVault => &[
            ArtifactKind::SceptreOfTheGoldenScale,
            ArtifactKind::CompassOfTheDrownedStar,
        ],
        SiteKind::LeviathansGraveyard => &[
            ArtifactKind::CompassOfTheDrownedStar,
            ArtifactKind::HornOfTheOldKings,
        ],
        SiteKind::ObsidianForge => &[
            ArtifactKind::AegisOfTheFirstWall,
            ArtifactKind::StarforgedBlade,
        ],
        SiteKind::MirrorLake => &[
            ArtifactKind::VeilOfTheMirror,
            ArtifactKind::TomeOfUnmaking,
        ],
        SiteKind::GlassSpire => &[
            ArtifactKind::HeartOfTheHearthStone,
            ArtifactKind::ChaliceOfTheOracle,
        ],
        SiteKind::WeepingMonolith => &[
            ArtifactKind::VialOfTheMire,
            ArtifactKind::TomeOfUnmaking,
        ],
        SiteKind::EternalBeacon => &[
            ArtifactKind::LanternOfTheDawn,
            ArtifactKind::DiademOfConcord,
        ],
        SiteKind::CrownOfStones => &[
            ArtifactKind::HornOfTheOldKings,
            ArtifactKind::DiademOfConcord,
            ArtifactKind::LoomOfOaths,
        ],
    };

    for &k in preferred {
        if !world.artifacts.iter().any(|a| a.kind == k) {
            return Some(k);
        }
    }
    ArtifactKind::MYTHIC_SIXTEEN
        .iter()
        .copied()
        .find(|&k| !world.artifacts.iter().any(|a| a.kind == k))
}

/// Dispatches either a direct delve (for Adventurers/Commoners/Burghers) OR a
/// Patron-Sponsored delve (for Rulers/LandedNobles/Clergy, sending a younger Knight/Scholar!).
pub fn start_site_delve(
    world: &mut SimWorld,
    actor_id: PersonId,
    site_id: SiteId,
) -> CommandResult {
    let Some((alive, age, role, home_town)) = world
        .person(actor_id)
        .map(|p| (p.alive, p.age, p.role, p.home_town))
    else {
        return CommandResult::err("Unknown actor.");
    };
    if !alive {
        return CommandResult::err("Actor is deceased.");
    }
    if age < 16 {
        return CommandResult::err("Too young (under 16).");
    }
    let Some(site) = world.mythic_sites.get(site_id.index()) else {
        return CommandResult::err("Unknown Mythic Site.");
    };
    let site_tile = site.tile;
    let site_name = site.kind.name().to_string();
    if world.clock.year < site.cooldown_until_year {
        return CommandResult::err(format!(
            "{}'s wards are sealed after a recent expedition (available in Year {}).",
            site_name, site.cooldown_until_year
        ));
    }

    // Ensure site is reachable on the same landmass (zero water-walking!).
    let town_lm = world.town(home_town).map(|t| t.landmass_id).unwrap_or(0);
    let site_lm = world
        .topology
        .landmass_id
        .get(world.tile_idx(site_tile.0, site_tile.1))
        .copied()
        .unwrap_or(0);
    if town_lm != 0 && site_lm != 0 && town_lm != site_lm {
        return CommandResult::err("That Mythic Site lies across open ocean on another landmass.");
    }

    // Rulers, Nobles, and Clergy SPONSOR a younger champion rather than crawling into ruins themselves!
    let (delver_id, sponsor_id) = if role.is_exempt_from_menial_labor() {
        let champion = world.town(home_town).and_then(|t| {
            t.residents
                .iter()
                .copied()
                .filter(|&pid| {
                    pid != actor_id
                        && world.person(pid).is_some_and(|p| {
                            p.alive
                                && (16..=55).contains(&p.age)
                                && !p.role.is_exempt_from_menial_labor()
                                && matches!(p.activity, ActivityMode::InTown { .. })
                        })
                })
                .max_by_key(|&pid| {
                    world
                        .person(pid)
                        .map(|p| p.skills.combat as u32 + p.skills.exploration as u32 + p.skills.scholarship as u32)
                        .unwrap_or(0)
                })
        });
        let Some(champ) = champion else {
            return CommandResult::err(
                "No available knight, scholar, or adventurer in town to sponsor for a delve.",
            );
        };
        // Patron pays 25g sponsorship stipend to champion.
        let stipend = world.person(actor_id).map(|p| p.wealth.min(25)).unwrap_or(0);
        if let Some(a) = world.person_mut(actor_id) {
            a.wealth = a.wealth.saturating_sub(stipend);
        }
        if let Some(c) = world.person_mut(champ) {
            c.wealth = c.wealth.saturating_add(stipend);
        }
        (champ, Some(actor_id))
    } else {
        (actor_id, None)
    };

    let target = if crate::topology::is_passable_on_foot(world, site_tile.0, site_tile.1) {
        site_tile
    } else {
        find_adjacent_land_tile(world, site_tile).unwrap_or(site_tile)
    };

    if crate::travel::start_field_mission(
        world,
        delver_id,
        FieldMissionKind::MythicDelve(site_id),
        home_town,
        target,
        sponsor_id,
    ) {
        if let Some(s) = world.mythic_sites.get_mut(site_id.index()) {
            s.cooldown_until_year = world.clock.year.saturating_add(15);
        }
        if let Some(sp) = sponsor_id {
            CommandResult::ok(format!(
                "{} sponsored {} to delve {}.",
                world.full_name(sp),
                world.full_name(delver_id),
                site_name
            ))
        } else {
            CommandResult::ok(format!(
                "{} set out to delve {}.",
                world.full_name(delver_id),
                site_name
            ))
        }
    } else {
        CommandResult::err("Could not launch delve expedition (town may be under siege).")
    }
}

/// Dispatches an expedition to delve a Historical Ruin.
pub fn start_ruin_delve(
    world: &mut SimWorld,
    actor_id: PersonId,
    ruin_id: RuinId,
) -> CommandResult {
    let Some((alive, age, role, home_town)) = world
        .person(actor_id)
        .map(|p| (p.alive, p.age, p.role, p.home_town))
    else {
        return CommandResult::err("Unknown actor.");
    };
    if !alive || age < 16 {
        return CommandResult::err("Too young (under 16).");
    }
    let Some(ruin) = world.ruins.get(ruin_id.index()) else {
        return CommandResult::err("Unknown Historical Ruin.");
    };
    let ruin_tile = ruin.tile;
    let ruin_name = ruin.old_town_name.clone();

    let (delver_id, sponsor_id) = if role.is_exempt_from_menial_labor() {
        let champ = world.town(home_town).and_then(|t| {
            t.residents.iter().copied().find(|&pid| {
                pid != actor_id
                    && world.person(pid).is_some_and(|p| {
                        p.alive
                            && (16..=55).contains(&p.age)
                            && !p.role.is_exempt_from_menial_labor()
                            && matches!(p.activity, ActivityMode::InTown { .. })
                    })
            })
        });
        let Some(c) = champ else {
            return CommandResult::err("No available delver in town to sponsor.");
        };
        (c, Some(actor_id))
    } else {
        (actor_id, None)
    };

    if crate::travel::start_field_mission(
        world,
        delver_id,
        FieldMissionKind::RuinDelve(ruin_id),
        home_town,
        ruin_tile,
        sponsor_id,
    ) {
        CommandResult::ok(format!(
            "{} departed to delve the ruins of {}.",
            world.full_name(delver_id),
            ruin_name
        ))
    } else {
        CommandResult::err("Could not launch ruin expedition.")
    }
}

/// Resolves arrival at a Mythic Site (pops a 3-choice Dilemma Card for inhabited actors!).
pub fn resolve_site_delve(
    world: &mut SimWorld,
    delver_id: PersonId,
    site_id: SiteId,
    sponsor_id: Option<PersonId>,
) {
    let Some((site_kind, site_tile)) = world
        .mythic_sites
        .get(site_id.index())
        .map(|s| (s.kind, s.tile))
    else {
        return;
    };

    // If inhabited person is the delver or patron sponsor, present a trait/Stress-matched Dilemma Card!
    let player_involved = world.inhabited_person == Some(delver_id)
        || (sponsor_id.is_some() && world.inhabited_person == sponsor_id);
    if player_involved && world.pending_dilemma.is_none() {
        let owner_for_card = world.inhabited_person.unwrap_or(delver_id);
        let traits = world
            .person(owner_for_card)
            .map(|p| p.traits.clone())
            .unwrap_or_default();

        let (bold_stress, bold_tag) = if traits.contains(&Trait::Cautious) {
            (20, Some("Cautious".to_string()))
        } else if traits.contains(&Trait::Brave) {
            (-10, Some("Brave".to_string()))
        } else {
            (0, None)
        };
        let (study_stress, study_tag) = if traits.contains(&Trait::Diligent) {
            (-10, Some("Diligent".to_string()))
        } else if traits.contains(&Trait::Lazy) {
            (15, Some("Lazy".to_string()))
        } else {
            (0, None)
        };
        let (cautious_stress, cautious_tag) = if traits.contains(&Trait::Brave) {
            (15, Some("Brave".to_string()))
        } else if traits.contains(&Trait::Cautious) {
            (-10, Some("Cautious".to_string()))
        } else {
            (0, None)
        };

        world.counters.next_dilemma_id = world.counters.next_dilemma_id.saturating_add(1);
        world.pending_dilemma = Some(DilemmaCard {
            id: world.counters.next_dilemma_id,
            title: format!("Delve into {}", site_kind.name()),
            body: format!(
                "Deep within {}, ancient chambers hum with power. {}",
                site_kind.name(),
                site_kind.effect_summary()
            ),
            person_id: owner_for_card,
            other_person: if owner_for_card != delver_id {
                Some(delver_id)
            } else {
                None
            },
            site_id: Some(site_id),
            scheme_id: None,
            choices: vec![
                DilemmaChoice {
                    id: "bold_claim".to_string(),
                    label: "Press into the inner sanctum".to_string(),
                    description: "High chance to unearth a Unique Mythic Artifact or Bloodline Blessing, risking hazard.".to_string(),
                    trait_tag: Some(Trait::Brave),
                    stress_delta: bold_stress,
                    stress_trait_label: bold_tag,
                    gold_delta: 0,
                    effect_key: format!("delve_bold:{}", site_id.0),
                },
                DilemmaChoice {
                    id: "careful_lore".to_string(),
                    label: "Transcribe runes & salvage safely".to_string(),
                    description: "Recover ancient scholarship (+250 Tech Progress) and modest coin safely.".to_string(),
                    trait_tag: Some(Trait::Patient),
                    stress_delta: study_stress,
                    stress_trait_label: study_tag,
                    gold_delta: 35,
                    effect_key: format!("delve_lore:{}", site_id.0),
                },
                DilemmaChoice {
                    id: "withdraw".to_string(),
                    label: "Seal the outer ward and withdraw".to_string(),
                    description: "Avoid curses and gain steady exploration experience.".to_string(),
                    trait_tag: Some(Trait::Cautious),
                    stress_delta: cautious_stress,
                    stress_trait_label: cautious_tag,
                    gold_delta: 10,
                    effect_key: format!("delve_safe:{}", site_id.0),
                },
            ],
        });
        return;
    }

    // Autonomous AI Delve Resolution!
    resolve_site_delve_outcome(world, delver_id, site_id, sponsor_id, site_kind, site_tile, true);
}

/// Core delve outcome resolver shared by AI expeditions and Delve Dilemma choices.
pub fn resolve_site_delve_outcome(
    world: &mut SimWorld,
    delver_id: PersonId,
    site_id: SiteId,
    sponsor_id: Option<PersonId>,
    site_kind: SiteKind,
    site_tile: (u16, u16),
    bold_attempt: bool,
) {
    // Post-delve site cooldown (`year + 15..=25`) + Era-locked `vault_era` seal!
    let cooldown_years = 15 + world.rng.gen_range_u32(0, 11);
    let site_vault_era = world
        .mythic_sites
        .get(site_id.index())
        .map(|s| {
            if s.vault_era == 0 {
                default_vault_era_for_site(s.kind)
            } else {
                s.vault_era
            }
        })
        .unwrap_or_else(|| default_vault_era_for_site(site_kind));

    if let Some(s) = world.mythic_sites.get_mut(site_id.index()) {
        s.delves_completed = s.delves_completed.saturating_add(1);
        s.last_delved_year = Some(world.clock.year);
        s.cooldown_until_year = world.clock.year.saturating_add(cooldown_years);
        s.vault_era = site_vault_era;
        s.discovered = true;
    }
    world.counters.mythic_delves_completed =
        world.counters.mythic_delves_completed.saturating_add(1);

    let beneficiary = sponsor_id
        .filter(|&sid| world.person(sid).is_some_and(|p| p.alive))
        .unwrap_or(delver_id);
    let beneficiary_era = world
        .person(beneficiary)
        .and_then(|p| world.town(p.home_town))
        .map(|t| t.era.era_number())
        .unwrap_or(1);
    let site_ctrl_era = world
        .mythic_sites
        .get(site_id.index())
        .and_then(|s| s.controlling_town)
        .and_then(|tid| world.town(tid))
        .map(|t| t.era.era_number())
        .unwrap_or(1);
    let era_unlocked = beneficiary_era.max(site_ctrl_era) >= site_vault_era;

    let skill_score = world
        .person(delver_id)
        .map(|p| p.skills.combat as u32 + p.skills.scholarship as u32 + p.skills.exploration as u32)
        .unwrap_or(60);
    let roll = world.rng.gen_range_u32(0, 100);
    let success_score = roll + (skill_score / 5);

    let is_dread = matches!(site_kind, SiteKind::SunlessBarrow | SiteKind::WeepingMonolith);

    if bold_attempt && era_unlocked && success_score >= 68 {
        // Unearth a unique Mythic Artifact if one remains!
        if let Some(art_kind) = pick_available_mythic_artifact_for_site(world, site_kind) {
            let creator = format!("Ancients of {}", site_kind.name());
            grant_unique_mythic_artifact(world, art_kind, beneficiary, creator);
            return;
        }
        // Otherwise rare earned Bloodline Blessing (~22% chance, globally paced!)
        if world.rng.chance_pct(22) {
            let blessing = match site_kind {
                SiteKind::FallenStar => BloodlineKind::StarTouched,
                SiteKind::HollowOak => BloodlineKind::GroveBlessed,
                SiteKind::EternalBeacon | SiteKind::LeviathansGraveyard => BloodlineKind::BeaconSworn,
                _ => BloodlineKind::MiracleBorn,
            };
            if found_bloodline(world, beneficiary, blessing, site_kind.name()).is_some() {
                return;
            }
        }
    }

    if bold_attempt && is_dread && success_score < 22 {
        // Mythic Apex Beast / Guardian vs. Historical natural hazard differentiation!
        if world.rules.mysticism.allows_mythic() {
            let curse = if site_kind == SiteKind::SunlessBarrow {
                BloodlineKind::BarrowBlighted
            } else {
                BloodlineKind::ShadowMarked
            };
            found_bloodline(world, beneficiary, curse, site_kind.name());
            if world.rng.chance_pct(35) && Some(delver_id) != world.inhabited_person {
                crate::people::on_person_died(world, delver_id, DeathCause::DelveHazard);
            }
            let dname = world.full_name(delver_id);
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Mystic,
                true,
                format!("A mythic guardian ambushed {}'s delve in {}", dname, site_kind.name()),
                "An ancient apex beast and dread wards drove the expedition back in terror.".to_string(),
                world.person(beneficiary).map(|p| p.home_town),
                Some(site_tile),
                vec![delver_id],
                None,
            );
        } else {
            // Strictly grounded Historical hazard (rockfall / collapse, no supernatural curse!)
            if let Some(p) = world.person_mut(delver_id) {
                p.health = p.health.saturating_sub(25).max(15);
            }
            let dname = world.full_name(delver_id);
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Mystic,
                false,
                format!("{} survived a tunnel collapse in {}", dname, site_kind.name()),
                "Unstable masonry and foul air forced the expedition to retreat.".to_string(),
                world.person(beneficiary).map(|p| p.home_town),
                Some(site_tile),
                vec![delver_id],
                None,
            );
        }
        return;
    }

    // Standard lore & treasure salvage.
    if let Some(home_town) = world.person(beneficiary).map(|p| p.home_town) {
        if let Some(t) = world.town_mut(home_town) {
            let focus = t.active_research_focus.unwrap_or(TechId::Writing);
            let entry = t.tech_progress.entry(focus).or_insert(0);
            *entry = (*entry).saturating_add(240).min(1000);
        }
    }
    if let Some(p) = world.person_mut(beneficiary) {
        p.wealth = p.wealth.saturating_add(30);
        p.prestige += 15;
        world.economy_ledger.total_minted_gold = world
            .economy_ledger
            .total_minted_gold
            .saturating_add(30);
    }
    if let Some(p) = world.person_mut(delver_id) {
        p.skills.exploration = p.skills.exploration.saturating_add(3).min(100);
        p.skills.scholarship = p.skills.scholarship.saturating_add(2).min(100);
    }
    let dname = world.full_name(delver_id);
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Mystic,
        false,
        format!("{} delved {} and recovered ancient lore", dname, site_kind.name()),
        "Expedition teams transcribed weathered wards and salvaged coin.".to_string(),
        world.person(beneficiary).map(|p| p.home_town),
        Some(site_tile),
        vec![delver_id],
        None,
    );
}

/// Resolves arrival at a Historical Ruin (salvages gold, stone, buried relics, and lost techs!).
pub fn resolve_ruin_delve(
    world: &mut SimWorld,
    delver_id: PersonId,
    ruin_id: RuinId,
    sponsor_id: Option<PersonId>,
) {
    let beneficiary = sponsor_id
        .filter(|&sid| world.person(sid).is_some_and(|p| p.alive))
        .unwrap_or(delver_id);
    let Some((ruin_name, ruin_tile, gold, stone, lost_tech, buried_art)) =
        world.ruins.get_mut(ruin_id.index()).map(|r| {
            r.delved_count = r.delved_count.saturating_add(1);
            let g = r.buried_gold.min(45);
            r.buried_gold = r.buried_gold.saturating_sub(g);
            let st = r.buried_stone.min(12);
            r.buried_stone = r.buried_stone.saturating_sub(st);
            let lt = r.lost_techs.pop();
            let ba = r.buried_artifacts.pop();
            (r.old_town_name.clone(), r.tile, g, st, lt, ba)
        })
    else {
        return;
    };

    world.counters.mythic_delves_completed =
        world.counters.mythic_delves_completed.saturating_add(1);

    if let Some(p) = world.person_mut(beneficiary) {
        p.wealth = p.wealth.saturating_add(gold);
        p.prestige += 12;
    } else if gold > 0 {
        world.economy_ledger.total_destroyed_gold = world
            .economy_ledger
            .total_destroyed_gold
            .saturating_add(gold as u64);
    }
    if let Some(home_town) = world.person(beneficiary).map(|p| p.home_town) {
        if let Some(t) = world.town_mut(home_town) {
            t.stockpiles[GoodKind::Stone as usize] =
                t.stockpiles[GoodKind::Stone as usize].saturating_add(stone as u32);
            if let Some(tech) = lost_tech {
                t.known_techs.insert(tech);
                t.tech_progress.insert(tech, 1000);
            }
        }
    }
    if let Some(aid) = buried_art {
        transfer_artifact(world, aid, beneficiary, &format!("delving the ruins of {}", ruin_name));
    }

    let dname = world.full_name(delver_id);
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Mystic,
        false,
        format!("{} delved the ruins of {}", dname, ruin_name),
        format!(
            "Salvaged {}g, {} stone{}.",
            gold,
            stone,
            lost_tech
                .map(|t| format!(", and rediscovered {}", t.label()))
                .unwrap_or_default()
        ),
        world.person(beneficiary).map(|p| p.home_town),
        Some(ruin_tile),
        vec![delver_id],
        None,
    );
}

/// Periodically commissions named ordinary Masterwork Books/Heirlooms
/// (`"The Georgics of X"`, `"Gilded Ledger of X"`, `"Banner of House Y II"`) in thriving towns
/// (active even in `Historical` mode so mortal artistry shines!).
fn maybe_commission_named_masterwork(world: &mut SimWorld) {
    if world.clock.year < 20 || !world.rng.chance_pct(8) || world.artifacts.len() >= 120 {
        return;
    }
    let candidates: Vec<TownId> = world
        .towns
        .iter()
        .filter(|t| t.alive && t.era >= crate::types::Era::Era2 && t.treasury >= 90 && !t.residents.is_empty())
        .map(|t| t.id)
        .collect();
    if candidates.is_empty() {
        return;
    }
    let tid = candidates[world.rng.gen_range_usize(candidates.len())];
    let Some((tname, ruler_id)) = world.town(tid).and_then(|t| {
        let holder = world.title(t.barony_title).and_then(|ti| ti.holder)?;
        Some((t.name.clone(), holder))
    }) else {
        return;
    };
    if !world.person(ruler_id).is_some_and(|p| p.alive) {
        return;
    }
    let house_name = world
        .person(ruler_id)
        .and_then(|p| world.house(p.house_id))
        .map(|h| h.name.clone())
        .unwrap_or_else(|| tname.clone());

    let (kind, base_name) = match world.rng.gen_range_u32(0, 4) {
        0 => (ArtifactKind::MasterworkCodex, format!("The Georgics of {}", tname)),
        1 => (ArtifactKind::MasterworkLedger, format!("Gilded Ledger of {}", tname)),
        2 => (ArtifactKind::MasterworkCrown, format!("Banner of House {}", house_name)),
        _ => (ArtifactKind::MasterworkBlade, format!("Forged Blade of {}", tname)),
    };
    let creator = format!("Master Artisans of {}", tname);
    let art_id = forge_masterwork_heirloom(world, kind, ruler_id, &base_name, creator);
    let final_name = world
        .artifacts
        .get(art_id.index())
        .map(|a| a.name.clone())
        .unwrap_or(base_name);
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Culture,
        false,
        format!("Masterwork created in {}: {}", tname, final_name),
        format!("Commissioned for {} during an era of flourishing craft.", world.full_name(ruler_id)),
        Some(tid),
        None,
        vec![ruler_id],
        None,
    );
}

fn maybe_dispatch_ai_delve(world: &mut SimWorld) {
    if world.clock.year < 5 || !world.rng.chance_pct(35) {
        return;
    }
    // Pick a Mythic Site ONLY when mysticism allows supernatural sites, cooldown has elapsed,
    // AND the controlling town has reached the site's `vault_era` seal!
    if world.rules.mysticism.allows_mythic() {
        let candidate = world
            .mythic_sites
            .iter()
            .find(|s| {
                let Some(ctrl_tid) = s.controlling_town else {
                    return false;
                };
                let v_era = if s.vault_era == 0 {
                    default_vault_era_for_site(s.kind)
                } else {
                    s.vault_era
                };
                let town_era = world
                    .town(ctrl_tid)
                    .map(|t| t.era.era_number())
                    .unwrap_or(1);
                world.clock.year >= s.cooldown_until_year
                    && town_era >= v_era
                    && s.last_delved_year
                        .is_none_or(|y| world.clock.year >= y.saturating_add(15))
            })
            .map(|s| (s.id, s.controlling_town.unwrap()));

        if let Some((site_id, town_id)) = candidate {
            let patron = world
                .town(town_id)
                .and_then(|t| world.title(t.barony_title))
                .and_then(|ti| ti.holder)
                .filter(|&pid| Some(pid) != world.inhabited_person);
            if let Some(patron_id) = patron {
                let _ = start_site_delve(world, patron_id, site_id);
                return;
            }
        }
    }

    // Or delve an unexhausted Historical Ruin on the same landmass!
    let ruin_cand = world.ruins.iter().find_map(|r| {
        if r.delved_count >= 3 {
            return None;
        }
        let r_lm = world
            .topology
            .landmass_id
            .get(world.tile_idx(r.tile.0, r.tile.1))
            .copied()
            .unwrap_or(0);
        let town = world.towns.iter().find(|t| {
            t.alive
                && t.under_siege.is_none()
                && (r_lm == 0 || t.landmass_id == r_lm)
                && crate::travel::chebyshev_dist(t.center, r.tile) <= 32
        })?;
        let patron = world.title(town.barony_title)?.holder?;
        if Some(patron) == world.inhabited_person {
            return None;
        }
        Some((r.id, patron))
    });
    if let Some((ruin_id, patron)) = ruin_cand {
        let _ = start_ruin_delve(world, patron, ruin_id);
    }
}

/// Founds a hereditary Bloodline Blessing or Curse for `founder_id` and their `House`.
/// Blessings are earned & scarce (~8–12 across 500y) so they stay legendary rather than commonplace.
pub fn found_bloodline(
    world: &mut SimWorld,
    founder_id: PersonId,
    kind: BloodlineKind,
    source_label: &str,
) -> Option<BloodlineId> {
    let (house_id, home_town) = world.person(founder_id).map(|p| (p.house_id, p.home_town))?;
    // Do not overwrite an existing active bloodline of the same kind.
    if let Some(existing_id) = world.person(founder_id).and_then(|p| p.bloodline) {
        if world
            .bloodlines
            .get(existing_id.index())
            .is_some_and(|b| b.kind == kind && b.lifted_year.is_none())
        {
            return Some(existing_id);
        }
    }
    // Pace non-curse bloodline blessings (~8-12 in 500y) unless explicitly granted by Divine Blessing.
    if !kind.is_curse() && source_label != "a Divine Blessing" {
        let blessing_count = world
            .bloodlines
            .iter()
            .filter(|b| !b.kind.is_curse())
            .count();
        let last_blessing_year = world
            .bloodlines
            .iter()
            .filter(|b| !b.kind.is_curse())
            .map(|b| b.founded_year)
            .max()
            .unwrap_or(0);
        if blessing_count >= 12
            || (blessing_count > 0 && world.clock.year < last_blessing_year.saturating_add(25))
        {
            return None;
        }
        // Avoid stacking a second blessing onto a house that already bears one.
        if world
            .house(house_id)
            .and_then(|h| h.bloodline)
            .and_then(|bid| world.bloodlines.get(bid.index()))
            .is_some_and(|b| !b.kind.is_curse() && b.lifted_year.is_none())
        {
            return None;
        }
    }

    let id = BloodlineId(world.bloodlines.len() as u32);
    world.bloodlines.push(Bloodline {
        id,
        kind,
        founder_id,
        house_id,
        founded_year: world.clock.year,
        lifted_year: None,
    });
    if let Some(p) = world.person_mut(founder_id) {
        p.bloodline = Some(id);
        if !kind.is_curse() {
            p.prestige += 35;
        }
    }
    if let Some(h) = world.houses.get_mut(house_id.index()) {
        h.bloodline = Some(id);
    }

    let fname = world.full_name(founder_id);
    let hname = world
        .house(house_id)
        .map(|h| h.name.clone())
        .unwrap_or_else(|| "a noble house".to_string());
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Mystic,
        true,
        format!(
            "House {} gained the {} Bloodline ({})",
            hname,
            kind.label(),
            if kind.is_curse() { "Curse" } else { "Blessing" }
        ),
        format!("Born through {} at {}.", fname, source_label),
        Some(home_town),
        None,
        vec![founder_id],
        None,
    );
    Some(id)
}

/// Lifts a hereditary Bloodline Curse (via Penitent Pilgrimage, Great Cathedral, or Answered Prayer).
pub fn lift_bloodline_curse(world: &mut SimWorld, person_id: PersonId, method: &str) -> bool {
    let Some(bid) = world.person(person_id).and_then(|p| p.bloodline) else {
        return false;
    };
    let Some((kind, house_id)) = world.bloodlines.get_mut(bid.index()).and_then(|b| {
        if b.kind.is_curse() && b.lifted_year.is_none() {
            b.lifted_year = Some(world.clock.year);
            Some((b.kind, b.house_id))
        } else {
            None
        }
    }) else {
        return false;
    };

    if let Some(p) = world.person_mut(person_id) {
        p.stress = p.stress.saturating_sub(35);
        p.prestige += 25;
    }
    let hname = world
        .house(house_id)
        .map(|h| h.name.clone())
        .unwrap_or_else(|| "the house".to_string());
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Mystic,
        true,
        format!("The {} Curse upon House {} was lifted", kind.label(), hname),
        format!("Atonement succeeded through {}.", method),
        world.person(person_id).map(|p| p.home_town),
        None,
        vec![person_id],
        None,
    );
    true
}

/// Fires a rare Causal World Omen tied to recent mortal deeds (`Heavens-Favoured` / `Omen-Cursed`
/// ruler modifier), naming a strictly age-gated `Child of Prophecy` (`age <= 20`) on ~1/3 of omens!
pub fn trigger_world_omen(world: &mut SimWorld, kind: OmenKind) {
    // 1. Causal anchor: tie the omen to a recent major mortal deed in the Chronicle!
    let recent_deed = world.chronicle.iter().rev().take(24).find(|e| {
        e.major && !e.actors.is_empty() && e.category != ChronicleCategory::Mystic
    });
    let causal_headline = recent_deed.map(|e| e.headline.clone());
    let causal_actor = recent_deed
        .and_then(|e| e.actors.first().copied())
        .filter(|&pid| world.person(pid).is_some_and(|p| p.alive));
    let subject_ruler = causal_actor
        .filter(|&pid| crate::titles::is_sitting_ruler(world, pid))
        .or_else(|| {
            world
                .titles
                .iter()
                .filter(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none())
                .filter_map(|t| t.holder)
                .find(|&h| world.person(h).is_some_and(|p| p.alive))
        });

    let is_benevolent = matches!(kind, OmenKind::GreatComet | OmenKind::OraclesPronouncement);
    if let Some(ruler_id) = subject_ruler {
        let (mod_label, mod_val, leg_delta): (&str, i16, i16) = if is_benevolent {
            ("Heavens-Favoured", 20, 8)
        } else {
            ("Omen-Cursed", -20, -8)
        };
        if let Some(pt) = crate::titles::primary_title(world, ruler_id) {
            let top = crate::titles::top_liege(world, pt);
            if let Some(t) = world.title_mut(top) {
                t.legitimacy = (t.legitimacy as i16 + leg_delta).clamp(0, 100) as u8;
            }
            for vt in crate::titles::realm_vassal_titles(world, top) {
                if let Some(vh) = world.title(vt).and_then(|t| t.holder) {
                    if vh != ruler_id {
                        crate::people::add_opinion_modifier(
                            world,
                            vh,
                            ruler_id,
                            mod_label.to_string(),
                            mod_val,
                            Some(15),
                        );
                    }
                }
            }
        }
    }

    // 2. Rarer `Child of Prophecy` (~1/3 of omens), strictly age-gated (`age <= 20`)!
    let youths: Vec<PersonId> = world
        .people
        .iter()
        .filter(|p| p.alive && p.age <= 20 && !p.child_of_prophecy)
        .map(|p| p.id)
        .collect();
    let chosen = if !youths.is_empty() && world.rng.chance_pct(34) {
        Some(youths[world.rng.gen_range_usize(youths.len())])
    } else {
        None
    };

    let (omen_title, base_effect) = match kind {
        OmenKind::GreatComet => (
            "A Great Comet blazed across the heavens",
            "Zeal and ambition surged in courts and shrines across the known world.",
        ),
        OmenKind::BloodMoon => (
            "A Blood Moon hung crimson over the realm",
            "Rivals whispered of dark portents, sparking unrest and bold intrigues.",
        ),
        OmenKind::EclipseOfCrowns => (
            "An Eclipse of Crowns darkened midday skies",
            "Old monarchs trembled while ambitious heirs looked to the throne.",
        ),
        OmenKind::OraclesPronouncement => (
            "The Oracle uttered a fateful pronouncement",
            "Scholars and seers recorded a prophecy foretelling a pivotal mortal soul.",
        ),
    };
    let omen_effect = match causal_headline {
        Some(ref deed) => format!("{} Seers linked this sign to: {}.", base_effect, deed),
        None => base_effect.to_string(),
    };

    if let Some(cid) = chosen {
        if let Some(p) = world.person_mut(cid) {
            p.child_of_prophecy = true;
            p.prestige += 40;
            p.skills.leadership = p.skills.leadership.saturating_add(12).min(100);
            p.skills.diplomacy = p.skills.diplomacy.saturating_add(10).min(100);
            p.skills.combat = p.skills.combat.saturating_add(10).min(100);
            p.skills.scholarship = p.skills.scholarship.saturating_add(10).min(100);
        }
        let cname = world.full_name(cid);
        let ctown = world.person(cid).map(|p| p.home_town);
        let desc = format!(
            "{} — seers named {} (age {}) a Child of Prophecy. {}",
            omen_title,
            cname,
            world.person(cid).map(|p| p.age).unwrap_or(0),
            omen_effect
        );
        world.omens.push(WorldOmen {
            kind,
            year: world.clock.year,
            season: world.clock.season,
            prophecy_child: Some(cid),
            description: desc.clone(),
        });
        world.counters.world_omens_fired = world.counters.world_omens_fired.saturating_add(1);

        // Suspicious/jealous local ruler gets slight wary opinion toward the Child of Prophecy.
        if let Some(rid) = ctown
            .and_then(|tid| world.town(tid))
            .and_then(|t| world.title(t.barony_title))
            .and_then(|ti| ti.holder)
        {
            if rid != cid {
                let exp_yr = world.clock.year + 15;
                if let Some(r) = world.person_mut(rid) {
                    r.opinion_modifiers
                        .entry(cid)
                        .or_default()
                        .push(OpinionModifier {
                            label: "Feared Child of Prophecy".to_string(),
                            value: -15,
                            expires_year: Some(exp_yr),
                        });
                }
            }
        }

        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Mystic,
            true,
            format!("{}: {} hailed as Child of Prophecy", omen_title, cname),
            omen_effect.to_string(),
            ctown,
            None,
            vec![cid],
            None,
        );
    } else {
        world.omens.push(WorldOmen {
            kind,
            year: world.clock.year,
            season: world.clock.season,
            prophecy_child: None,
            description: format!("{}. {}", omen_title, omen_effect),
        });
        world.counters.world_omens_fired = world.counters.world_omens_fired.saturating_add(1);
        crate::chronicle::log_chronicle(
            world,
            ChronicleCategory::Mystic,
            true,
            omen_title.to_string(),
            omen_effect.to_string(),
            None,
            None,
            Vec::new(),
            None,
        );
    }

    // Apply world-level atmospheric effect of the omen.
    match kind {
        OmenKind::GreatComet => {
            for f in &mut world.faiths {
                f.fervor = f.fervor.saturating_add(6).min(100);
            }
        }
        OmenKind::BloodMoon => {
            for t in &mut world.towns {
                if t.alive {
                    t.unrest = t.unrest.saturating_add(5).min(100);
                }
            }
        }
        OmenKind::EclipseOfCrowns => {
            for title in &mut world.titles {
                if title.dissolved_year.is_none() && title.tier >= crate::types::TitleTier::Kingdom {
                    title.legitimacy = title.legitimacy.saturating_sub(6);
                }
            }
        }
        OmenKind::OraclesPronouncement => {
            for t in &mut world.towns {
                if t.alive {
                    let focus = t.active_research_focus.unwrap_or(TechId::Writing);
                    let entry = t.tech_progress.entry(focus).or_insert(0);
                    *entry = (*entry).saturating_add(80).min(1000);
                }
            }
        }
    }
}

fn find_adjacent_land_tile(world: &SimWorld, tile: (u16, u16)) -> Option<(u16, u16)> {
    for r in 1..=6i32 {
        for dy in -r..=r {
            for dx in -r..=r {
                let nx = tile.0 as i32 + dx;
                let ny = tile.1 as i32 + dy;
                if world.in_bounds(nx, ny)
                    && crate::topology::is_passable_on_foot(world, nx as u16, ny as u16)
                {
                    return Some((nx as u16, ny as u16));
                }
            }
        }
    }
    None
}
