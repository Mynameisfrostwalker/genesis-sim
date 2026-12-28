//! Inhabit Mode: Canonical Role Bar Classification, All 39 Targeted Click-Any-NPC Interactions
//! with Transparent Acceptance/Hook/Trait-Stress Math, Locked Commoner Career & Property Ladder,
//! 4x5-Step Life Paths, Dilemma Cards, Child Age-Gating (<16), `WalkToTile`, Succession Handoff,
//! Watchlist Pins, Auto-Slow Filter, and Unified `PlayerCommand` Dispatch.
//! Owned in Wave 2B by `sim-war-mystic`.

use crate::id::{
    BuildingId, CampId, CultureId, HookId, LoanId, OrderId,
    PersonId, PropertyId, SchemeId, SecretId, ShipId, TitleId, TownId,
};
use crate::types::{
    ActivityMode, AuthorityLevel, Betrothal, Building, BuildingKind, BurgherRank, CampKind,
    ChronicleCategory, CommandResult, CommonerWork, CopingTrait, CouncilSeat, CropKind,
    CulturalTradition, Culture, DeathCause, DebtLoan, DilemmaCard, DilemmaChoice, DiplomaticPact,
    FeudalContract, FieldMission, FieldMissionKind, FoundingOrigin, GovernmentForm,
    HeirCandidate, HolyOrder, HookStrength, InhabitGateAction, InteractionKind, InteractionOption,
    LandlessCamp, LifePathKind, LifePathProgress, ObligationLevel, OpinionModifier, OrderKind,
    OutcastKind, PactKind, PlayerCommand, Property, RelationshipKind, RoleBarKind, SchemeKind,
    Secret, SecretKind, Ship, ShipKind, SignatureOrderKind, SocialRole, SuccessionHandoff,
    SuccessionLaw, TechId, TerrainKind, Title, TitleTier, TownTask, Trait, WarDirective,
    WarOutcome, WayOfLife, CULTURE_HYBRID_MIN_ACCEPTANCE, LIFE_PATH_TOTAL_STEPS, MIN_TOWN_SPACING,
};
use crate::world::SimWorld;
use std::collections::{BTreeMap, BTreeSet};

/// Daily inhabit checks: Succession Handoff on death, 5-step Life Path progression,
/// and Mental Break Dilemma Cards when Stress reaches 100.
pub fn step_day_inhabit(world: &mut SimWorld) {
    let Some(pid) = world.inhabited_person else {
        return;
    };

    // 1. Check Succession Handoff if inhabited character died!
    if world.person(pid).is_some_and(|p| !p.alive) {
        if world.pending_handoff.is_none() {
            let handoff = build_succession_handoff(world, pid);
            world.pending_handoff = Some(handoff);
        }
        return;
    }

    // 2. Enforce locked vocation flag while inhabited.
    if let Some(p) = world.person_mut(pid) {
        p.occupation_locked = true;
    }

    // 3. Check 5-step Life Path objective completion (`step 1..=5`, always `step X of 5`!).
    check_life_path_progress(world, pid);

    // 4. Mental Break Dilemma Card when Stress hits 100!
    if world.pending_dilemma.is_none()
        && world.person(pid).is_some_and(|p| p.stress >= 100)
        && can_fire_ambient_card(world, "mental_break")
    {
        fire_mental_break_dilemma(world, pid);
        record_ambient_card_fired(world, "mental_break");
        return;
    }

    // 5. Recurring Role-Specific Life Path Dilemma Cards (`E-10`, spam-protected!)
    if world.pending_dilemma.is_none()
        && world.clock.day_in_season == 4
        && world.person(pid).is_some_and(|p| {
            p.alive && p.age >= 16 && !matches!(p.activity, ActivityMode::Imprisoned { .. })
        })
        && world.rng.chance_pct(18)
    {
        maybe_fire_role_dilemma(world, pid);
    }
}

fn maybe_fire_role_dilemma(world: &mut SimWorld, pid: PersonId) {
    let Some((role, lp_kind, traits, home_town)) = world
        .person(pid)
        .map(|p| (p.role, p.life_path.as_ref().map(|l| l.kind), p.traits.clone(), p.home_town))
    else {
        return;
    };
    let path_theme = lp_kind.unwrap_or(match role {
        SocialRole::Burgher { .. } => LifePathKind::CraftAndMerchant,
        SocialRole::Clergy { .. } => LifePathKind::Faith,
        SocialRole::Outcast { .. } | SocialRole::Commoner { work: CommonerWork::Watchman } => {
            LifePathKind::SwordAndAdventurer
        }
        _ => return,
    });
    let kind_key = match path_theme {
        LifePathKind::CraftAndMerchant => "role_merchant_guild",
        LifePathKind::SwordAndAdventurer => "role_sword_contract",
        LifePathKind::Shadow => "role_shadow_auction",
        LifePathKind::Faith => "role_faith_trial",
    };
    if !can_fire_ambient_card(world, kind_key) {
        return;
    }
    let tname = world
        .town(home_town)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "the town".to_string());

    let (title, body, choices) = match path_theme {
        LifePathKind::CraftAndMerchant => (
            "Guild Price-Fixing Vote",
            format!(
                "Senior merchants in {} propose locking stall prices high through the coming season. Your vote could tip the guild hall.",
                tname
            ),
            vec![
                DilemmaChoice {
                    id: "cartel".to_string(),
                    label: "Back the price cartel (+30g)".to_string(),
                    description: "Pocket a handsome guild dividend (+30g, +2 Trading).".to_string(),
                    trait_tag: Some(Trait::Greedy),
                    stress_delta: if traits.contains(&Trait::Honest) { 18 } else if traits.contains(&Trait::Greedy) { -10 } else { 0 },
                    stress_trait_label: if traits.contains(&Trait::Honest) { Some("Honest".to_string()) } else if traits.contains(&Trait::Greedy) { Some("Greedy".to_string()) } else { None },
                    gold_delta: 30,
                    effect_key: "role_skill:trading:2".to_string(),
                },
                DilemmaChoice {
                    id: "fair_market".to_string(),
                    label: "Champion open fair prices (+20 Prestige)".to_string(),
                    description: "Win civic admiration, calm local unrest, and sharpen trade standing.".to_string(),
                    trait_tag: Some(Trait::Just),
                    stress_delta: if traits.contains(&Trait::Greedy) { 15 } else if traits.contains(&Trait::Generous) { -12 } else { 0 },
                    stress_trait_label: if traits.contains(&Trait::Greedy) { Some("Greedy".to_string()) } else if traits.contains(&Trait::Generous) { Some("Generous".to_string()) } else { None },
                    gold_delta: 0,
                    effect_key: "role_prestige:20".to_string(),
                },
            ],
        ),
        LifePathKind::SwordAndAdventurer => (
            "Caravan Escort Contract",
            format!(
                "A wealthy factor departing {} seeks seasoned blades to guard a silver wagon through bandit country.",
                tname
            ),
            vec![
                DilemmaChoice {
                    id: "escort".to_string(),
                    label: "Lead the armed escort (+35g, +3 Combat)".to_string(),
                    description: "Ride point against highwaymen for coin and martial reputation.".to_string(),
                    trait_tag: Some(Trait::Brave),
                    stress_delta: if traits.contains(&Trait::Cautious) { 16 } else if traits.contains(&Trait::Brave) { -10 } else { 0 },
                    stress_trait_label: if traits.contains(&Trait::Cautious) { Some("Cautious".to_string()) } else if traits.contains(&Trait::Brave) { Some("Brave".to_string()) } else { None },
                    gold_delta: 35,
                    effect_key: "role_skill:combat:3".to_string(),
                },
                DilemmaChoice {
                    id: "drill".to_string(),
                    label: "Drill the town watch instead (+20 Prestige)".to_string(),
                    description: "Earn lasting respect from local officers (+2 Leadership, +20 Prestige).".to_string(),
                    trait_tag: Some(Trait::Just),
                    stress_delta: -6,
                    stress_trait_label: None,
                    gold_delta: 10,
                    effect_key: "role_skill:leadership:2".to_string(),
                },
            ],
        ),
        LifePathKind::Shadow => (
            "Secret-Brokering Auction",
            format!(
                "A hooded courier in {} offers you a sealed ledger implicating a prominent local household.",
                tname
            ),
            vec![
                DilemmaChoice {
                    id: "sell".to_string(),
                    label: "Broker the secrets to rivals (+30g, +3 Intrigue)".to_string(),
                    description: "Turn whispered scandal into quiet coin and sharper spycraft.".to_string(),
                    trait_tag: Some(Trait::Deceitful),
                    stress_delta: if traits.contains(&Trait::Honest) { 20 } else if traits.contains(&Trait::Deceitful) { -12 } else { 0 },
                    stress_trait_label: if traits.contains(&Trait::Honest) { Some("Honest".to_string()) } else if traits.contains(&Trait::Deceitful) { Some("Deceitful".to_string()) } else { None },
                    gold_delta: 30,
                    effect_key: "role_skill:intrigue:3".to_string(),
                },
                DilemmaChoice {
                    id: "burn".to_string(),
                    label: "Burn the ledger quietly (+15 Prestige, -12 Stress)".to_string(),
                    description: "Keep your hands clean and earn quiet gratitude.".to_string(),
                    trait_tag: Some(Trait::Honest),
                    stress_delta: -12,
                    stress_trait_label: None,
                    gold_delta: 0,
                    effect_key: "role_prestige:15".to_string(),
                },
            ],
        ),
        LifePathKind::Faith => (
            "Heresy & Alms Hearing",
            format!(
                "An outspoken dissenter in {} has stirred the congregation. The local clergy look to you for counsel.",
                tname
            ),
            vec![
                DilemmaChoice {
                    id: "mercy".to_string(),
                    label: "Preach mercy & distribute alms (+6 Favour, +20 Prestige)".to_string(),
                    description: "Calm civic unrest and deepen your spiritual reputation (-10g).".to_string(),
                    trait_tag: Some(Trait::Compassionate),
                    stress_delta: if traits.contains(&Trait::Cruel) { 15 } else if traits.contains(&Trait::Compassionate) { -14 } else { -4 },
                    stress_trait_label: if traits.contains(&Trait::Cruel) { Some("Cruel".to_string()) } else if traits.contains(&Trait::Compassionate) { Some("Compassionate".to_string()) } else { None },
                    gold_delta: -10,
                    effect_key: "role_favour:6".to_string(),
                },
                DilemmaChoice {
                    id: "orthodoxy".to_string(),
                    label: "Defend strict doctrine (+3 Scholarship, +15 Prestige)".to_string(),
                    description: "Rally the faithful through learned disputation.".to_string(),
                    trait_tag: Some(Trait::Zealous),
                    stress_delta: 0,
                    stress_trait_label: None,
                    gold_delta: 0,
                    effect_key: "role_skill:scholarship:3".to_string(),
                },
            ],
        ),
    };

    world.counters.next_dilemma_id = world.counters.next_dilemma_id.saturating_add(1);
    world.pending_dilemma = Some(DilemmaCard {
        id: world.counters.next_dilemma_id,
        title: title.to_string(),
        body,
        person_id: pid,
        other_person: None,
        site_id: None,
        scheme_id: None,
        choices,
    });
    record_ambient_card_fired(world, kind_key);
}

/// Ambient card spam prevention: enforces 8-year (`256`-day) per-card-kind cooldown,
/// 2-year (`64`-day) global cooldown, and never fires the same `kind_key` twice in a row.
pub fn can_fire_ambient_card(world: &SimWorld, kind_key: &str) -> bool {
    let today = world.clock.total_days;
    if world.counters.last_ambient_card_day > 0
        && today < world.counters.last_ambient_card_day.saturating_add(64)
    {
        return false;
    }
    if world.counters.last_ambient_card_kind == kind_key {
        return false;
    }
    if let Some(&last_day) = world.counters.ambient_card_cooldowns.get(kind_key) {
        if today < last_day.saturating_add(256) {
            return false;
        }
    }
    true
}

/// Records an ambient dilemma card firing into the cooldown ledger.
pub fn record_ambient_card_fired(world: &mut SimWorld, kind_key: &str) {
    let today = world.clock.total_days;
    if world.counters.last_ambient_card_kind == kind_key
        && world.counters.last_ambient_card_day > 0
        && today < world.counters.last_ambient_card_day.saturating_add(256)
    {
        world.counters.insult_card_spam_events =
            world.counters.insult_card_spam_events.saturating_add(1);
    }
    world.counters.last_ambient_card_day = today;
    world.counters.last_ambient_card_kind = kind_key.to_string();
    world
        .counters
        .ambient_card_cooldowns
        .insert(kind_key.to_string(), today);
}

/// Canonical Inhabit Mode button gate checking live world state for all 13 action categories
/// and returning crisp 1-line `"Locked: ..."` reasons when prerequisites are unmet.
pub fn inhabit_button_gate(
    world: &SimWorld,
    person_id: PersonId,
    action: InhabitGateAction,
) -> Result<(), &'static str> {
    let Some(p) = world.person(person_id) else {
        return Err("Locked: Unknown character.");
    };
    if !p.alive {
        return Err("Locked: Character is deceased.");
    }
    if p.age < 16 {
        return Err("Locked: Must be at least 16 years old.");
    }
    if matches!(p.activity, ActivityMode::Imprisoned { .. }) {
        return Err("Locked: Cannot act while imprisoned.");
    }
    let home = p.home_town;
    let known_other_towns: Vec<TownId> = world
        .town(home)
        .map(|t| {
            t.known_towns
                .iter()
                .copied()
                .filter(|&kt| kt != home && world.town(kt).is_some_and(|ot| ot.alive))
                .collect()
        })
        .unwrap_or_default();
    let my_title = crate::titles::primary_title(world, person_id);
    let my_top = my_title.map(|t| crate::titles::top_liege(world, t));
    let has_known_foreign_realm = known_other_towns.iter().any(|&kt| {
        crate::titles::town_top_realm(world, kt).is_some_and(|r| Some(r) != my_top)
    });

    match action {
        InhabitGateAction::Migrate => {
            if crate::titles::is_sitting_ruler(world, person_id) {
                return Err("Locked: Sitting rulers cannot abandon their realm.");
            }
            if known_other_towns.is_empty() {
                return Err("Locked: Discover another living town first.");
            }
            Ok(())
        }
        InhabitGateAction::LeadSettlers => {
            let pop = world.town(home).map(|t| t.residents.len()).unwrap_or(0);
            if pop < 10 {
                return Err("Locked: Home town needs at least 10 residents to spare settlers.");
            }
            Ok(())
        }
        InhabitGateAction::TradeTrip => {
            if known_other_towns.is_empty() {
                return Err("Locked: Discover a trading destination first.");
            }
            Ok(())
        }
        InhabitGateAction::SendEnvoy => {
            if my_title.is_none() {
                return Err("Locked: Only sitting rulers can dispatch envoys.");
            }
            if !has_known_foreign_realm {
                return Err("Locked: Discover a foreign realm first.");
            }
            Ok(())
        }
        InhabitGateAction::WarAndPeace => {
            if my_title.is_none() {
                return Err("Locked: Only sitting rulers can wage war or negotiate peace.");
            }
            let at_war = !active_wars_for_ruler(world, person_id).is_empty();
            if !at_war && !has_known_foreign_realm {
                return Err("Locked: No active wars and no known foreign realms.");
            }
            Ok(())
        }
        InhabitGateAction::VassalCharter => {
            let Some(top) = my_top else {
                return Err("Locked: Must hold a sovereign title.");
            };
            if crate::titles::realm_vassal_titles(world, top).is_empty() {
                return Err("Locked: No landed vassals under your crown.");
            }
            Ok(())
        }
        InhabitGateAction::JoinFaction => {
            let Some(pt) = my_title else {
                return Err("Locked: Only landed vassals can join realm factions.");
            };
            if world.title(pt).is_some_and(|t| t.de_facto_liege.is_none()) {
                return Err("Locked: Independent sovereigns have no liege to oppose.");
            }
            Ok(())
        }
        InhabitGateAction::RivalAction => {
            let has_target = world.town(home).is_some_and(|tw| {
                tw.residents.iter().any(|&rid| {
                    rid != person_id
                        && world.person(rid).is_some_and(|rp| rp.alive && rp.age >= 16)
                })
            });
            if !has_target {
                return Err("Locked: No eligible adult rivals or nobles in town.");
            }
            Ok(())
        }
        InhabitGateAction::Enlist => {
            let has_force = world.camps.iter().any(|c| c.active)
                || world.town(home).is_some_and(|t| t.garrison_strength > 0);
            if !has_force {
                return Err("Locked: No garrison or active mercenary camp available.");
            }
            Ok(())
        }
        InhabitGateAction::Delve => {
            let has_ruin = world.ruins.iter().any(|r| {
                !r.resettled
                    && (r.buried_gold > 0
                        || !r.buried_artifacts.is_empty()
                        || !r.lost_techs.is_empty())
            });
            let has_site = world.rules.mysticism.allows_mythic()
                && world.mythic_sites.iter().any(|s| s.discovered);
            if !has_ruin && !has_site {
                return Err("Locked: No discovered mythic sites or active ruins.");
            }
            Ok(())
        }
        InhabitGateAction::WarDirective => {
            if my_title.is_none() {
                return Err("Locked: Only sitting rulers can set war directives.");
            }
            if active_wars_for_ruler(world, person_id).is_empty() {
                return Err("Locked: Realm is currently at peace.");
            }
            Ok(())
        }
        InhabitGateAction::CultureHybrid => {
            if world.clock.year < 45 {
                return Err("Locked: Cultural hybridization requires Year 45+.");
            }
            let my_cul = p.culture_id;
            let has_eligible = world.cultures.get(my_cul.index()).is_some_and(|c| {
                c.acceptance
                    .iter()
                    .any(|(&other, &acc)| other != my_cul && acc >= CULTURE_HYBRID_MIN_ACCEPTANCE)
            });
            if !has_eligible {
                return Err("Locked: Needs 50%+ cultural acceptance with another culture.");
            }
            Ok(())
        }
        InhabitGateAction::FoundColony => {
            let ready = world.town(home).is_some_and(|t| {
                (t.has_ocean_access && t.dock_tier >= 1)
                    || !t.charted_inland_sites.is_empty()
                    || t.residents.len() >= 10
            });
            if !ready {
                return Err("Locked: Requires a coastal port, a charted inland site, or 10+ residents.");
            }
            Ok(())
        }
    }
}

/// Authoritative classifier for the Inhabit bottom action bar.
/// Strictly checks `age < 16` FIRST (`ChildLocked`), then `TitleGraph::is_sitting_ruler`
/// (including active regents and landed High Priests/Archons/Mayors) SECOND (`Ruler`).
pub fn classify_role_bar(world: &SimWorld, person_id: PersonId) -> RoleBarKind {
    let Some(p) = world.person(person_id) else {
        return RoleBarKind::CommonerBurgher;
    };
    if p.age < 16 {
        return RoleBarKind::ChildLocked;
    }
    let is_regent = world.titles.iter().any(|t| {
        t.dissolved_year.is_none()
            && t.regent.as_ref().is_some_and(|r| r.regent_id == person_id)
    });
    // An unlanded Head of Faith gets the Clergy bar (not Ruler bar, whose actions require a title!).
    if crate::titles::primary_title(world, person_id).is_some()
        || is_regent
        || matches!(p.role, SocialRole::Ruler { .. })
    {
        return RoleBarKind::Ruler;
    }
    match p.role {
        SocialRole::Child => RoleBarKind::ChildLocked,
        SocialRole::Ruler { .. } => RoleBarKind::Ruler,
        SocialRole::Clergy { .. } => RoleBarKind::Clergy,
        SocialRole::LandedNoble { .. } => RoleBarKind::Noble,
        SocialRole::Outcast { .. } => RoleBarKind::LandlessCamp,
        SocialRole::Burgher { .. }
        | SocialRole::Commoner { .. }
        | SocialRole::ImpoverishedGentry { .. } => RoleBarKind::CommonerBurgher,
    }
}

/// Helper for Ruler `War & Peace` UI/commands: strictly hides `Offer Peace` while at peace
/// and returns exact active war enemy names when at war!
pub fn active_wars_for_ruler(world: &SimWorld, person_id: PersonId) -> Vec<(crate::id::WarId, String, i32)> {
    let Some(primary) = crate::titles::primary_title(world, person_id) else {
        return Vec::new();
    };
    let top = crate::titles::top_liege(world, primary);
    world
        .active_wars
        .iter()
        .filter(|w| w.involves(top) || w.involves(primary))
        .map(|w| {
            let my_realm = if w.involves(top) { top } else { primary };
            let enemy_name = if w.is_attacker_side(my_realm) {
                w.defender_names_snapshot
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "the enemy".to_string())
            } else {
                w.attacker_names_snapshot
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "the enemy".to_string())
            };
            (w.id, enemy_name, w.score_for(my_realm))
        })
        .collect()
}

/// All 39 canonical targeted click-any-NPC interactions.
const ALL_INTERACTIONS: [(InteractionKind, &str, &str, u32); 39] = [
    // Social (8)
    (InteractionKind::Sway, "Sway", "Social", 0),
    (InteractionKind::Befriend, "Befriend", "Social", 0),
    (InteractionKind::Seduce, "Seduce", "Social", 0),
    (InteractionKind::GiftGold, "Send Gift (25g)", "Social", 25),
    (InteractionKind::InviteToFeast, "Invite to Feast (20g)", "Social", 20),
    (InteractionKind::ChallengeDuel, "Challenge to Duel", "Social", 0),
    (InteractionKind::InsultDenounce, "Denounce Rival", "Social", 0),
    (InteractionKind::SwearVengeance, "Swear Vengeance", "Social", 0),
    // Craft / Property / Apprenticeship (6)
    (InteractionKind::TradeGoods, "Trade Goods", "Craft & Property", 10),
    (InteractionKind::AskToApprentice, "Ask to Apprentice", "Craft & Property", 0),
    (InteractionKind::TakeAsApprentice, "Take as Apprentice", "Craft & Property", 0),
    (InteractionKind::BuyProperty, "Buy / Upgrade Property", "Craft & Property", 40),
    (InteractionKind::GiveArtifact, "Gift Artifact", "Craft & Property", 0),
    (InteractionKind::SponsorDelve, "Sponsor Mythic Delve (25g)", "Craft & Property", 25),
    // Dynastic (6)
    (InteractionKind::ProposeMarriage, "Propose Marriage", "Dynastic", 0),
    (InteractionKind::ArrangeBetrothal, "Arrange Betrothal", "Dynastic", 0),
    (InteractionKind::BreakBetrothal, "Break Betrothal", "Dynastic", 0),
    (InteractionKind::AssignWard, "Assign Ward / Hostage", "Dynastic", 0),
    (InteractionKind::LegitimizeBastard, "Legitimize Bastard", "Dynastic", 25),
    (InteractionKind::DemandConversion, "Demand Conversion", "Dynastic", 0),
    // Intrigue (9)
    (InteractionKind::PrySecret, "Pry for Secrets", "Intrigue", 0),
    (InteractionKind::ExposeSecret, "Expose Secret", "Intrigue", 0),
    (InteractionKind::BlackmailForHook, "Blackmail for Hook", "Intrigue", 0),
    (InteractionKind::StartMurderScheme, "Plot Murder", "Intrigue", 15),
    (InteractionKind::StartAbductScheme, "Plot Abduction", "Intrigue", 15),
    (InteractionKind::StartFabricateClaim, "Fabricate Claim (30g)", "Intrigue", 30),
    (InteractionKind::StartPalaceCoup, "Plot Palace Coup", "Intrigue", 20),
    (InteractionKind::StartStealArtifact, "Plot Artifact Theft", "Intrigue", 15),
    (InteractionKind::RecruitSchemeAgent, "Recruit Co-Conspirator (15g)", "Intrigue", 15),
    // Feudal / Civic / Diplomacy (10)
    (InteractionKind::AppointCouncil, "Appoint to Council", "Feudal & Civic", 0),
    (InteractionKind::DismissCouncil, "Dismiss from Council", "Feudal & Civic", 0),
    (InteractionKind::GrantTitle, "Grant Title", "Feudal & Civic", 0),
    (InteractionKind::RevokeTitle, "Revoke Title", "Feudal & Civic", 0),
    (InteractionKind::ModifyFeudalContract, "Modify Feudal Contract", "Feudal & Civic", 0),
    (InteractionKind::Imprison, "Imprison", "Feudal & Civic", 0),
    (InteractionKind::Execute, "Execute Prisoner", "Feudal & Civic", 0),
    (InteractionKind::BanishExile, "Banish into Exile", "Feudal & Civic", 0),
    (InteractionKind::Pardon, "Pardon & Release", "Feudal & Civic", 0),
    (InteractionKind::EnnobleOrKnight, "Ennoble / Dub Knight", "Feudal & Civic", 20),
];

/// Returns ALL 39 targeted click-any-NPC interactions between `actor` and `target`
/// with live opinion/acceptance % math, Hook availability, child `< 16` gate,
/// `SwearVengeance` deduplication, and strictly trait-matched Stress preview!
pub fn get_targeted_interactions(
    world: &SimWorld,
    actor: PersonId,
    target: PersonId,
) -> Vec<InteractionOption> {
    let (Some(a), Some(t)) = (world.person(actor), world.person(target)) else {
        return Vec::new();
    };
    if actor == target || !a.alive || !t.alive {
        return Vec::new();
    }

    let op = crate::people::compute_opinion_breakdown(world, target, actor).total;
    let is_child = a.age < 16;
    let is_imprisoned = matches!(a.activity, ActivityMode::Imprisoned { .. });
    let actor_primary = crate::titles::primary_title(world, actor);
    let actor_is_ruler = matches!(a.role, SocialRole::Ruler { .. })
        && (actor_primary.is_some() || crate::titles::regency_title(world, actor).is_some());
    let target_imprisoned = matches!(t.activity, ActivityMode::Imprisoned { .. });
    let already_sworn = a.relations.get(&target) == Some(&RelationshipKind::SwornVengeance);

    let available_hook = world
        .hooks
        .iter()
        .find(|h| !h.spent && h.holder_id == actor && h.target_id == target)
        .map(|h| (h.id, h.strength));

    let has_known_secret = world
        .secrets
        .iter()
        .any(|s| !s.exposed && s.owner_id == target && s.known_by.contains(&actor));
    let has_active_scheme = world
        .schemes
        .iter()
        .any(|s| s.active && s.owner_id == actor && s.target_id != target);
    let target_has_artifact = !t.artifacts.is_empty();
    let actor_has_artifact = !a.artifacts.is_empty();
    let actor_has_site = world.rules.mysticism.allows_mythic()
        && world.mythic_sites.iter().any(|s| s.discovered);
    let target_is_own_faith_head = world.faiths.iter().any(|f| {
        f.head_of_faith == Some(target) && a.faith_id == Some(f.id)
    });

    let mut out = Vec::with_capacity(ALL_INTERACTIONS.len());
    for &(kind, label, category, gold_cost) in &ALL_INTERACTIONS {
        // 1. Remove blind generic BuyProperty from NPC interaction lists (lives in typed visited-town modal!)
        if kind == InteractionKind::BuyProperty {
            continue;
        }
        // 2. STRICT Role Filtering: NEVER return Ruler-only Feudal & Civic actions to non-Rulers
        //    (`role_leaked_interactions == 0`)!
        let is_ruler_only = matches!(
            kind,
            InteractionKind::AppointCouncil
                | InteractionKind::DismissCouncil
                | InteractionKind::GrantTitle
                | InteractionKind::RevokeTitle
                | InteractionKind::ModifyFeudalContract
                | InteractionKind::Imprison
                | InteractionKind::Execute
                | InteractionKind::BanishExile
                | InteractionKind::Pardon
                | InteractionKind::EnnobleOrKnight
        );
        if is_ruler_only && !actor_is_ruler {
            continue;
        }
        // 3. STRICT Live Target Validity Filtering (zero dead/impossible actions cluttering panels)
        let on_actor_council = actor_primary
            .and_then(|pt| world.title(pt))
            .is_some_and(|ti| ti.council.contains(target));
        let target_is_my_vassal = actor_primary.is_some_and(|ap| {
            crate::titles::primary_title(world, target).is_some_and(|tt| {
                let my_top = crate::titles::top_liege(world, ap);
                tt != my_top && crate::titles::top_liege(world, tt) == my_top
            })
        });
        let hide_for_target = match kind {
            InteractionKind::Execute | InteractionKind::Pardon => !target_imprisoned,
            InteractionKind::Imprison | InteractionKind::BanishExile => {
                target_imprisoned || target_is_own_faith_head
            }
            InteractionKind::DismissCouncil => !on_actor_council,
            InteractionKind::AppointCouncil => on_actor_council || t.age < 16 || target_imprisoned,
            InteractionKind::RevokeTitle | InteractionKind::ModifyFeudalContract => {
                !target_is_my_vassal
            }
            InteractionKind::EnnobleOrKnight => {
                t.age < 16 || crate::titles::is_sitting_ruler(world, target)
            }
            InteractionKind::BreakBetrothal => a.betrothal.is_none() || a.betrothal != t.betrothal,
            InteractionKind::LegitimizeBastard => {
                !t.is_bastard || (t.father != Some(actor) && t.mother != Some(actor))
            }
            InteractionKind::AssignWard => !(8..=15).contains(&t.age),
            InteractionKind::ExposeSecret | InteractionKind::BlackmailForHook => !has_known_secret,
            InteractionKind::StartStealArtifact => !target_has_artifact,
            InteractionKind::GiveArtifact => !actor_has_artifact,
            InteractionKind::SponsorDelve => {
                !actor_has_site || t.age < 16 || crate::titles::is_sitting_ruler(world, target)
            }
            InteractionKind::RecruitSchemeAgent => !has_active_scheme,
            InteractionKind::ProposeMarriage => {
                t.age < 16 || a.spouse.is_some() || t.spouse.is_some()
            }
            InteractionKind::ArrangeBetrothal => {
                a.spouse.is_some() || t.spouse.is_some() || a.betrothal.is_some() || t.betrothal.is_some()
            }
            InteractionKind::SwearVengeance => already_sworn,
            _ => false,
        };
        if hide_for_target {
            continue;
        }

        let mut enabled = true;
        let mut disabled_reason: Option<String> = None;

        if is_child {
            enabled = false;
            disabled_reason = Some("Too young (under 16)".to_string());
        } else if is_imprisoned && !matches!(kind, InteractionKind::Sway | InteractionKind::GiftGold) {
            enabled = false;
            disabled_reason = Some("Cannot act while imprisoned.".to_string());
        } else if a.wealth < gold_cost {
            enabled = false;
            disabled_reason = Some(format!("Requires {}g (have {}g).", gold_cost, a.wealth));
        } else {
            match kind {
                InteractionKind::SwearVengeance => {
                    if already_sworn {
                        enabled = false;
                        disabled_reason =
                            Some("Already sworn vengeance against this target.".to_string());
                    }
                }
                InteractionKind::ProposeMarriage => {
                    if t.age < 16 || a.spouse.is_some() || t.spouse.is_some() {
                        enabled = false;
                        disabled_reason = Some("Both must be unmarried adults (16+).".to_string());
                    }
                }
                InteractionKind::ArrangeBetrothal => {
                    if a.betrothal.is_some() || t.betrothal.is_some() || a.spouse.is_some() || t.spouse.is_some() {
                        enabled = false;
                        disabled_reason = Some("Already married or betrothed.".to_string());
                    }
                }
                InteractionKind::BreakBetrothal => {
                    if a.betrothal.is_none() || a.betrothal != t.betrothal {
                        enabled = false;
                        disabled_reason = Some("No active betrothal with this person.".to_string());
                    }
                }
                InteractionKind::AssignWard => {
                    if !(8..=15).contains(&t.age) {
                        enabled = false;
                        disabled_reason = Some("Wards must be youths aged 8–15.".to_string());
                    }
                }
                InteractionKind::LegitimizeBastard => {
                    if !t.is_bastard || (t.father != Some(actor) && t.mother != Some(actor)) {
                        enabled = false;
                        disabled_reason = Some("Target is not your unlegitimized bastard child.".to_string());
                    }
                }
                InteractionKind::ExposeSecret | InteractionKind::BlackmailForHook => {
                    if !has_known_secret {
                        enabled = false;
                        disabled_reason = Some("You hold no unexposed secret on this target.".to_string());
                    }
                }
                InteractionKind::StartStealArtifact => {
                    if !target_has_artifact {
                        enabled = false;
                        disabled_reason = Some("Target holds no artifacts to steal.".to_string());
                    }
                }
                InteractionKind::GiveArtifact => {
                    if !actor_has_artifact {
                        enabled = false;
                        disabled_reason = Some("You hold no artifacts to gift.".to_string());
                    }
                }
                InteractionKind::SponsorDelve => {
                    if !actor_has_site {
                        enabled = false;
                        disabled_reason = Some("No discovered Mythic Site available.".to_string());
                    }
                }
                InteractionKind::RecruitSchemeAgent => {
                    if !has_active_scheme {
                        enabled = false;
                        disabled_reason = Some("You have no active scheme needing an agent.".to_string());
                    }
                }
                InteractionKind::AppointCouncil
                | InteractionKind::DismissCouncil
                | InteractionKind::GrantTitle
                | InteractionKind::RevokeTitle
                | InteractionKind::ModifyFeudalContract
                | InteractionKind::Imprison
                | InteractionKind::BanishExile
                | InteractionKind::EnnobleOrKnight => {
                    if !actor_is_ruler {
                        enabled = false;
                        disabled_reason = Some("Requires sitting Ruler rank.".to_string());
                    } else if kind == InteractionKind::Imprison && target_is_own_faith_head {
                        enabled = false;
                        disabled_reason =
                            Some("Cannot arrest your own faith's Head of Faith.".to_string());
                    } else if kind == InteractionKind::DismissCouncil {
                        let on_council = actor_primary
                            .and_then(|pt| world.title(pt))
                            .is_some_and(|ti| ti.council.contains(target));
                        if !on_council {
                            enabled = false;
                            disabled_reason = Some("Target is not on your council.".to_string());
                        }
                    } else if kind == InteractionKind::RevokeTitle {
                        let has_title = crate::titles::primary_title(world, target).is_some();
                        if !has_title {
                            enabled = false;
                            disabled_reason = Some("Target holds no revocable title.".to_string());
                        }
                    }
                }
                InteractionKind::Execute | InteractionKind::Pardon
                    if (!actor_is_ruler || !target_imprisoned) => {
                        enabled = false;
                        disabled_reason = Some("Target must be your prisoner.".to_string());
                    }
                _ => {}
            }
        }

        // Acceptance math breakdown.
        let mut reasons = Vec::new();
        let dip_bonus = (a.skills.diplomacy as i16) / 4;
        let base_acc: Option<i16> = match kind {
            InteractionKind::ProposeMarriage
            | InteractionKind::ArrangeBetrothal
            | InteractionKind::Befriend
            | InteractionKind::Seduce
            | InteractionKind::InviteToFeast
            | InteractionKind::AskToApprentice
            | InteractionKind::TakeAsApprentice
            | InteractionKind::DemandConversion
            | InteractionKind::RecruitSchemeAgent
            | InteractionKind::ModifyFeudalContract => {
                let op_term = op / 2;
                reasons.push(("Target Opinion".to_string(), op_term));
                reasons.push(("Your Diplomacy".to_string(), dip_bonus));
                let mut total = 35 + op_term + dip_bonus;
                if let Some((_, str_h)) = available_hook {
                    let hval = if str_h == HookStrength::Strong { 55 } else { 25 };
                    reasons.push(("Hook Leverage".to_string(), hval));
                    total += hval;
                }
                Some(total.clamp(5, 100))
            }
            _ => None,
        };

        // Strictly Trait-Matched Stress Preview (NEVER mismatched to an unowned trait!).
        let (stress_delta, stress_trait_tag) = preview_trait_stress(&a.traits, kind);

        out.push(InteractionOption {
            kind,
            label: label.to_string(),
            category: category.to_string(),
            enabled,
            disabled_reason,
            acceptance_pct: base_acc,
            acceptance_reasons: reasons,
            stress_delta,
            stress_trait_tag,
            can_use_hook: available_hook.map(|(hid, _)| hid),
            gold_cost,
        });
    }
    out
}

fn preview_trait_stress(traits: &[Trait], kind: InteractionKind) -> (i16, Option<String>) {
    match kind {
        InteractionKind::Execute
        | InteractionKind::Imprison
        | InteractionKind::BanishExile
        | InteractionKind::StartMurderScheme
        | InteractionKind::StartAbductScheme => {
            if traits.contains(&Trait::Compassionate) {
                (25, Some("Compassionate".to_string()))
            } else if traits.contains(&Trait::Cruel) {
                (-15, Some("Cruel".to_string()))
            } else if traits.contains(&Trait::Honest)
                && matches!(kind, InteractionKind::StartMurderScheme | InteractionKind::StartAbductScheme)
            {
                (20, Some("Honest".to_string()))
            } else {
                (0, None)
            }
        }
        InteractionKind::BlackmailForHook
        | InteractionKind::StartFabricateClaim
        | InteractionKind::StartStealArtifact
        | InteractionKind::StartPalaceCoup => {
            if traits.contains(&Trait::Honest) {
                (20, Some("Honest".to_string()))
            } else if traits.contains(&Trait::Just) {
                (15, Some("Just".to_string()))
            } else if traits.contains(&Trait::Deceitful) {
                (-10, Some("Deceitful".to_string()))
            } else {
                (0, None)
            }
        }
        InteractionKind::GiftGold | InteractionKind::GiveArtifact => {
            if traits.contains(&Trait::Greedy) {
                (15, Some("Greedy".to_string()))
            } else if traits.contains(&Trait::Generous) {
                (-10, Some("Generous".to_string()))
            } else {
                (0, None)
            }
        }
        InteractionKind::ChallengeDuel => {
            if traits.contains(&Trait::Cautious) {
                (20, Some("Cautious".to_string()))
            } else if traits.contains(&Trait::Brave) {
                (-10, Some("Brave".to_string()))
            } else {
                (0, None)
            }
        }
        InteractionKind::Sway | InteractionKind::Befriend | InteractionKind::InviteToFeast => {
            if traits.contains(&Trait::Shy) {
                (15, Some("Shy".to_string()))
            } else if traits.contains(&Trait::Gregarious) {
                (-10, Some("Gregarious".to_string()))
            } else {
                (0, None)
            }
        }
        InteractionKind::Pardon => {
            if traits.contains(&Trait::Wrathful) {
                (15, Some("Wrathful".to_string()))
            } else if traits.contains(&Trait::Compassionate) {
                (-12, Some("Compassionate".to_string()))
            } else {
                (0, None)
            }
        }
        _ => (0, None),
    }
}

/// Unified command dispatcher for ALL `PlayerCommand` variants!
pub fn execute_command(world: &mut SimWorld, cmd: PlayerCommand) -> CommandResult {
    match cmd {
        PlayerCommand::NewWorld {
            seed,
            preset,
            starting_camps,
        } => {
            *world = SimWorld::new(seed, preset, starting_camps);
            CommandResult::ok("Generated new world.")
        }
        PlayerCommand::NewWorldWithRules {
            seed,
            preset,
            rules,
        } => {
            *world = SimWorld::new_with_rules(seed, preset, rules);
            CommandResult::ok(format!(
                "Generated new {} world ({}, {}).",
                rules.map_size.label(),
                world.preset.label(),
                rules.mysticism.label()
            ))
        }
        PlayerCommand::WalkToTile { x, y } => handle_walk_to_tile(world, x, y),
        PlayerCommand::SetAutoSlow { enabled, filter } => {
            world.auto_slow_enabled = enabled;
            world.auto_slow_filter = filter;
            CommandResult::ok("Updated Auto-Slow settings.")
        }
        PlayerCommand::DismissAutoSlowAlert => {
            world.auto_slow_alert = None;
            CommandResult::ok("Dismissed alert.")
        }
        PlayerCommand::AscendToGodMode => {
            if let Some(prev) = world.inhabited_person.take() {
                if let Some(p) = world.person_mut(prev) {
                    p.occupation_locked = false;
                }
            }
            world.pending_dilemma = None;
            CommandResult::ok("Ascended to God Mode.")
        }
        PlayerCommand::Inhabit(person_id) => {
            if !world.person(person_id).is_some_and(|p| p.alive) {
                return CommandResult::err("Cannot inhabit a deceased or unknown person.");
            }
            if let Some(prev) = world.inhabited_person {
                if let Some(p) = world.person_mut(prev) {
                    p.occupation_locked = false;
                }
            }
            world.inhabited_person = Some(person_id);
            world.pending_handoff = None;
            if let Some(p) = world.person_mut(person_id) {
                p.occupation_locked = true;
            }
            CommandResult::ok(format!("Now inhabiting {}.", world.full_name(person_id)))
        }
        PlayerCommand::SetDailyOrder(order) => {
            let Some(pid) = world.inhabited_person else {
                return CommandResult::err("Inhabit a character first to set daily orders.");
            };
            if let Some(p) = world.person_mut(pid) {
                p.daily_order = order;
                p.occupation_locked = true;
                CommandResult::ok("Updated daily routine order.")
            } else {
                CommandResult::err("Inhabited character not found.")
            }
        }
        PlayerCommand::SelectLifePath(kind) => {
            let Some(pid) = world.inhabited_person else {
                return CommandResult::err("Inhabit a character first.");
            };
            if world.person(pid).is_some_and(|p| p.age < 16) {
                return CommandResult::err("Too young (under 16).");
            }
            if let Some(p) = world.person_mut(pid) {
                p.life_path = Some(LifePathProgress {
                    kind,
                    step: 1,
                    completed: false,
                });
                CommandResult::ok(format!(
                    "Embarked on {} (step 1 of {}).",
                    kind.label(),
                    LIFE_PATH_TOTAL_STEPS
                ))
            } else {
                CommandResult::err("Inhabited character not found.")
            }
        }
        PlayerCommand::ToggleWatchPin(pin) => {
            if !world.watch_pins.remove(&pin) {
                world.watch_pins.insert(pin);
            }
            CommandResult::ok("Updated Watchlist pin.")
        }
        PlayerCommand::CastGodPower {
            power,
            tile,
            target_person,
            target_town,
        } => crate::god_mode::cast_god_power(world, power, tile, target_person, target_town),
        PlayerCommand::AnswerPrayer { prayer_id, accept } => {
            crate::god_mode::answer_prayer(world, prayer_id, accept)
        }
        PlayerCommand::ExecuteInteraction {
            target,
            kind,
            use_hook,
        } => handle_execute_interaction(world, target, kind, use_hook),
        PlayerCommand::ResolveDilemma {
            dilemma_id,
            choice_id,
        } => handle_resolve_dilemma(world, dilemma_id, &choice_id),
        PlayerCommand::CompleteSuccessionHandoff { next_person } => {
            world.pending_handoff = None;
            if let Some(next_id) = next_person {
                if !world.person(next_id).is_some_and(|p| p.alive) {
                    return CommandResult::err("Chosen heir is no longer alive.");
                }
                world.inhabited_person = Some(next_id);
                if let Some(p) = world.person_mut(next_id) {
                    p.occupation_locked = true;
                }
                CommandResult::ok(format!("Continuing legacy as {}.", world.full_name(next_id)))
            } else {
                world.inhabited_person = None;
                CommandResult::ok("Ascended to God Mode.")
            }
        }
        PlayerCommand::DeclareWar {
            target_realm,
            war_type,
            target_town,
        } => {
            let Some(pid) = require_adult_inhabited(world) else {
                return CommandResult::err("Too young (under 16) or not inhabiting a ruler.");
            };
            let Some(my_title) = crate::titles::primary_title(world, pid) else {
                return CommandResult::err("Only a sitting ruler can declare war.");
            };
            let my_top = crate::titles::top_liege(world, my_title);
            let atk = if crate::war::is_external_war_type(war_type) {
                my_top
            } else {
                my_title
            };
            match crate::war::declare_war(world, atk, target_realm, war_type, target_town, None) {
                Ok(wid) => CommandResult::ok(format!("Declared war (War #{}).", wid.0)),
                Err(e) => CommandResult::err(e),
            }
        }
        PlayerCommand::OfferPeace { war_id } => {
            let Some(pid) = require_adult_inhabited(world) else {
                return CommandResult::err("Too young (under 16) or not inhabiting a ruler.");
            };
            let Some(my_title) = crate::titles::primary_title(world, pid) else {
                return CommandResult::err("Only a sitting ruler can offer peace.");
            };
            let my_top = crate::titles::top_liege(world, my_title);
            let Some(war) = world
                .active_wars
                .iter()
                .find(|w| w.id == war_id && (w.involves(my_top) || w.involves(my_title)))
            else {
                return CommandResult::err("Your realm is not currently fighting that war.");
            };
            let my_realm = if war.involves(my_top) { my_top } else { my_title };
            let score = war.score_for(my_realm);
            let outcome = if score >= 50 {
                if war.is_attacker_side(my_realm) {
                    WarOutcome::AttackerVictory
                } else {
                    WarOutcome::DefenderVictory
                }
            } else if score <= -50 {
                if war.is_attacker_side(my_realm) {
                    WarOutcome::DefenderVictory
                } else {
                    WarOutcome::AttackerVictory
                }
            } else {
                WarOutcome::WhitePeace
            };
            crate::war::end_war(world, war_id, outcome);
            CommandResult::ok("Peace treaty signed and 12-year truce sealed.")
        }
        PlayerCommand::SendEnvoy {
            target_realm,
            pact_kind,
        } => {
            let Some(pid) = require_adult_inhabited(world) else {
                return CommandResult::err("Too young (under 16) or not inhabiting a ruler.");
            };
            let Some(my_title) = crate::titles::primary_title(world, pid) else {
                return CommandResult::err("Only a sitting ruler can dispatch diplomatic envoys.");
            };
            let my_top = crate::titles::top_liege(world, my_title);
            let target_top = crate::titles::top_liege(world, target_realm);
            if my_top == target_top {
                return CommandResult::err("Cannot send a foreign envoy to your own realm.");
            }
            if crate::war::are_realms_at_war(world, my_top, target_top) {
                return CommandResult::err("Cannot sign diplomatic pacts while at war.");
            }
            let my_cap = world.title(my_top).and_then(|t| t.capital_town.or(t.town_id));
            let tgt_cap = world
                .title(target_top)
                .and_then(|t| t.capital_town.or(t.town_id));
            if let (Some(ac), Some(dc)) = (my_cap, tgt_cap) {
                if !crate::diplomacy::can_towns_interact(world, ac, dc, true, false) {
                    return CommandResult::err("Target realm is not yet known or reachable.");
                }
                let already = world.pacts.iter().any(|p| {
                    p.kind == pact_kind
                        && ((p.realm_a == my_top && p.realm_b == target_top)
                            || (p.realm_a == target_top && p.realm_b == my_top))
                });
                if !already {
                    let id = world.alloc_pact_id();
                    world.pacts.push(DiplomaticPact {
                        id,
                        kind: pact_kind,
                        realm_a: my_top,
                        realm_b: target_top,
                        created_year: world.clock.year,
                    });
                }
                // Dispatch a visible DiplomaticEnvoy walker from capital to target capital!
                if let Some(dest_tile) = world.town(dc).map(|t| t.center) {
                    let envoy = world
                        .title(my_top)
                        .and_then(|t| t.council.chancellor)
                        .filter(|&cid| {
                            world.person(cid).is_some_and(|p| {
                                p.alive && matches!(p.activity, ActivityMode::InTown { .. })
                            })
                        })
                        .or_else(|| {
                            world.town(ac).and_then(|tw| {
                                tw.residents.iter().copied().find(|&rid| {
                                    rid != pid
                                        && !crate::titles::is_sitting_ruler(world, rid)
                                        && world.person(rid).is_some_and(|p| {
                                            p.alive
                                                && p.age >= 16
                                                && matches!(p.activity, ActivityMode::InTown { .. })
                                        })
                                })
                            })
                        });
                    if let Some(eid) = envoy {
                        let _ = crate::travel::start_field_mission(
                            world,
                            eid,
                            FieldMissionKind::DiplomaticEnvoy,
                            ac,
                            dest_tile,
                            Some(pid),
                        );
                    }
                }
                CommandResult::ok("Envoy dispatched on foot and diplomatic pact sealed.")
            } else {
                CommandResult::err("Target realm has no capital town.")
            }
        }
        PlayerCommand::SetRealmLaws {
            realm_id,
            tax,
            levy,
            authority,
            succession,
            zealous_policy,
        } => {
            let Some(pid) = require_adult_inhabited(world) else {
                return CommandResult::err("Too young (under 16) or not inhabiting a ruler.");
            };
            let owns = world
                .title(realm_id)
                .is_some_and(|t| t.dissolved_year.is_none() && t.holder == Some(pid));
            if !owns {
                return CommandResult::err("You do not hold that realm title.");
            }
            if let Some(t) = world.title_mut(realm_id) {
                if let Some(tx) = tax {
                    t.tax_law = tx;
                }
                if let Some(lv) = levy {
                    t.levy_law = lv;
                }
                if let Some(au) = authority {
                    t.crown_authority = au;
                }
                if let Some(su) = succession {
                    t.succession_law = su;
                }
                if let Some(zp) = zealous_policy {
                    t.religious_policy_zealous = zp;
                }
            }
            CommandResult::ok("Updated realm laws.")
        }
        PlayerCommand::SetWarDirective {
            realm_id,
            directive,
        } => {
            let Some(pid) = require_adult_inhabited(world) else {
                return CommandResult::err("Too young (under 16) or not inhabiting a ruler.");
            };
            if world.title(realm_id).is_some_and(|t| t.holder == Some(pid)) {
                if let Some(t) = world.title_mut(realm_id) {
                    t.war_directive = directive;
                }
                CommandResult::ok("Updated Realm War Directive.")
            } else {
                CommandResult::err("You do not hold that realm title.")
            }
        }
        PlayerCommand::SetResearchFocus { town_id, tech } => {
            if !can_govern_town(world, town_id) {
                return CommandResult::err("Only this town's ruler (or God Mode) may set research focus.");
            }
            if let Some(t) = world.town_mut(town_id) {
                t.active_research_focus = Some(tech);
                CommandResult::ok(format!("Set research focus to {}.", tech.label()))
            } else {
                CommandResult::err("Unknown town.")
            }
        }
        PlayerCommand::StartGreatWork { town_id, kind } => {
            if !can_govern_town(world, town_id) {
                return CommandResult::err("Only this town's ruler (or God Mode) may commission Great Works.");
            }
            match crate::buildings::start_great_work(world, town_id, kind) {
                Ok(()) => CommandResult::ok(format!("Began Great Work: {}.", kind.label())),
                Err(e) => CommandResult::err(e),
            }
        }
        PlayerCommand::ToggleQuarantine {
            town_id,
            quarantined,
        } => {
            if !can_govern_town(world, town_id) {
                return CommandResult::err("Only this town's ruler (or God Mode) may toggle quarantine.");
            }
            if let Some(t) = world.town_mut(town_id) {
                t.gates_quarantined = quarantined;
                CommandResult::ok(if quarantined {
                    "Closed town gates and harbour under quarantine."
                } else {
                    "Reopened town gates and harbour to trade."
                })
            } else {
                CommandResult::err("Unknown town.")
            }
        }
        PlayerCommand::CreateAndGrantDuchy { towns, recipient } => {
            handle_create_duchy(world, towns, recipient)
        }
        PlayerCommand::CreateAndGrantVassalKingdom { duchies, recipient } => {
            handle_create_vassal_kingdom(world, duchies, recipient)
        }
        PlayerCommand::RequestOrIssueBankLoan {
            lender_town,
            borrower_town,
            principal,
        } => {
            if lender_town == borrower_town || principal == 0 {
                return CommandResult::err("Invalid loan parameters.");
            }
            if !can_govern_town(world, lender_town) {
                return CommandResult::err("Only the lender town's ruler (or God Mode) may authorize a bank loan.");
            }
            if !crate::diplomacy::can_towns_interact(world, lender_town, borrower_town, true, false) {
                return CommandResult::err("Lender and borrower towns have no diplomatic contact.");
            }
            let avail = world.town(lender_town).map(|t| t.treasury).unwrap_or(0);
            if avail < principal {
                return CommandResult::err("Lender town lacks funds.");
            }
            let moved = crate::economy::transfer_town_gold(world, lender_town, borrower_town, principal);
            if moved == 0 {
                if let Some(l) = world.town_mut(lender_town) {
                    l.treasury = l.treasury.saturating_sub(principal);
                }
                if let Some(b) = world.town_mut(borrower_town) {
                    b.treasury = b.treasury.saturating_add(principal);
                }
            }
            let id = LoanId(world.loans.len() as u32);
            let due = principal + (principal * 20) / 100;
            world.loans.push(DebtLoan {
                id,
                borrower_town,
                creditor_town: Some(lender_town),
                creditor_guild: None,
                creditor_person: None,
                principal,
                amount_due: due,
                due_year: world.clock.year + 6,
                defaulted: false,
            });
            if let Some(b) = world.town_mut(borrower_town) {
                b.debt_total = b.debt_total.saturating_add(due);
            }
            CommandResult::ok(format!("Issued sovereign loan of {}g ({}g due in 6 years).", principal, due))
        }
        PlayerCommand::DelveSite { site_id } => {
            let Some(pid) = require_adult_inhabited(world) else {
                return CommandResult::err("Too young (under 16) or not inhabiting a character.");
            };
            if !world.rules.mysticism.allows_mythic() {
                return CommandResult::err("Mythic Sites are disabled in Historical mode.");
            }
            crate::mystic::start_site_delve(world, pid, site_id)
        }
        PlayerCommand::DelveRuin { ruin_id } => {
            let Some(pid) = require_adult_inhabited(world) else {
                return CommandResult::err("Too young (under 16) or not inhabiting a character.");
            };
            crate::mystic::start_ruin_delve(world, pid, ruin_id)
        }
        PlayerCommand::FoundFrontierTown { origin } => {
            let Some(pid) = require_adult_inhabited(world) else {
                return CommandResult::err("Too young (under 16) or not inhabiting a character.");
            };
            let home = world.person(pid).map(|p| p.home_town).unwrap_or(TownId(0));
            let target = find_frontier_site_same_landmass(world, home);
            let Some(dest) = target else {
                return CommandResult::err("No open habitable frontier found on this landmass.");
            };
            // Recruit 5-7 real accompanying volunteer settlers (NEVER a lonely Camp of 1!).
            let volunteers: Vec<PersonId> = world
                .town(home)
                .map(|t| {
                    let max_take = t.residents.len().saturating_sub(5).min(6);
                    t.residents
                        .iter()
                        .copied()
                        .filter(|&vid| {
                            vid != pid
                                && !crate::titles::is_sitting_ruler(world, vid)
                                && world.person(vid).is_some_and(|p| {
                                    p.alive
                                        && (16..=52).contains(&p.age)
                                        && matches!(p.activity, ActivityMode::InTown { .. })
                                })
                        })
                        .take(max_take)
                        .collect()
                })
                .unwrap_or_default();

            // Always dispatch a physical SettlerExpedition walking to the frontier site (no teleporting!)
            let mut party = vec![pid];
            party.extend(volunteers.iter().copied());
            if crate::travel::start_field_mission(
                world,
                pid,
                FieldMissionKind::SettlerExpedition,
                home,
                dest,
                None,
            ) {
                for vid in volunteers {
                    let _ = crate::travel::start_field_mission(
                        world,
                        vid,
                        FieldMissionKind::SettlerExpedition,
                        home,
                        dest,
                        Some(pid),
                    );
                }
                CommandResult::ok(format!(
                    "Departed on foot with {} companions to found {} on the frontier.",
                    party.len(),
                    origin.label()
                ))
            } else {
                CommandResult::err("Cannot launch settler expedition right now.")
            }
        }
        PlayerCommand::MoveCamp { target_tile } => {
            let Some(pid) = require_adult_inhabited(world) else {
                return CommandResult::err("Too young (under 16) or not inhabiting a character.");
            };
            if !world.in_bounds(target_tile.0 as i32, target_tile.1 as i32)
                || !crate::topology::is_passable_on_foot(world, target_tile.0, target_tile.1)
            {
                return CommandResult::err("Target tile is not walkable land.");
            }
            let camp_idx = world
                .camps
                .iter()
                .position(|c| c.active && c.leader_id == pid);
            let Some(ci) = camp_idx else {
                return CommandResult::err("You do not lead an active landless camp.");
            };
            let camp_id = world.camps[ci].id;
            let home_town = world.person(pid).map(|p| p.home_town).unwrap_or(TownId(0));
            world.camps[ci].target_tile = target_tile;
            let members = world.camps[ci].members.clone();
            // Captain & camp members physically march together!
            let _ = crate::travel::start_field_mission(
                world,
                pid,
                FieldMissionKind::CampMarch(camp_id),
                home_town,
                target_tile,
                None,
            );
            for mid in members {
                if mid != pid && world.person(mid).is_some_and(|p| p.alive) {
                    let _ = crate::travel::start_field_mission(
                        world,
                        mid,
                        FieldMissionKind::CampMarch(camp_id),
                        home_town,
                        target_tile,
                        None,
                    );
                }
            }
            CommandResult::ok(format!(
                "Camp breaking tents and marching together to ({}, {}).",
                target_tile.0, target_tile.1
            ))
        }
        PlayerCommand::LaunchConquestAdventure { target_town } => {
            let Some(pid) = require_adult_inhabited(world) else {
                return CommandResult::err("Too young (under 16) or not inhabiting a character.");
            };
            let Some(camp_id) = world
                .camps
                .iter()
                .find(|c| c.active && c.leader_id == pid)
                .map(|c| c.id)
            else {
                return CommandResult::err("Only an active Landless Camp captain can launch a Conquest Adventure.");
            };
            crate::war::resolve_conquest_adventure(world, camp_id, target_town)
        }
        PlayerCommand::PromoteCulturalAcceptance { target_culture } => {
            let Some(pid) = require_adult_inhabited(world) else {
                return CommandResult::err("Too young (under 16) or not inhabiting a character.");
            };
            let my_cul = world.person(pid).map(|p| p.culture_id);
            let Some(mc) = my_cul else {
                return CommandResult::err("Unknown culture.");
            };
            if mc == target_culture {
                return CommandResult::err("Already your own culture.");
            }
            if let Some(c) = world.cultures.get_mut(mc.index()) {
                let entry = c.acceptance.entry(target_culture).or_insert(30);
                *entry = (*entry).saturating_add(12).min(100);
            }
            if let Some(c) = world.cultures.get_mut(target_culture.index()) {
                let entry = c.acceptance.entry(mc).or_insert(30);
                *entry = (*entry).saturating_add(12).min(100);
            }
            CommandResult::ok("Promoted cultural acceptance (+12).")
        }
        PlayerCommand::FormHybridCulture { target_culture } => {
            handle_form_hybrid_culture(world, target_culture)
        }
        PlayerCommand::BuyOrCommissionProperty {
            town_id,
            kind,
            existing_property,
        } => handle_buy_or_commission_property(world, town_id, kind, existing_property),
        PlayerCommand::BuyPersonalTradeShip { town_id } => {
            handle_buy_personal_trade_ship(world, town_id)
        }
        PlayerCommand::EnlistInWatchOrCompany { town_id } => {
            handle_enlist_in_watch_or_company(world, town_id)
        }
        PlayerCommand::FoundAdventurerOrMercBand { kind } => {
            handle_found_adventurer_or_merc_band(world, kind)
        }
        PlayerCommand::BuyMayorCharterOrEnnoblement { town_id } => {
            handle_buy_mayor_charter_or_ennoblement(world, town_id)
        }
        PlayerCommand::GoOnPilgrimage { target_town } => {
            handle_go_on_pilgrimage(world, target_town)
        }
        PlayerCommand::TendPlagueOrPreach { town_id } => {
            handle_tend_plague_or_preach(world, town_id)
        }
        PlayerCommand::FoundOrJoinOrder { town_id } => handle_found_or_join_order(world, town_id),
        PlayerCommand::FoundInlandColony { site, origin } => {
            handle_found_inland_colony(world, site, origin)
        }
        PlayerCommand::SignatureRealmOrder {
            order,
            target_town,
            target_person,
        } => handle_signature_realm_order(world, order, target_town, target_person),
    }
}

fn has_visited_town(world: &SimWorld, pid: PersonId, town_id: TownId) -> bool {
    world
        .person(pid)
        .is_some_and(|p| p.home_town == town_id || p.visited_towns.contains(&town_id))
}

fn advance_life_path_step(
    world: &mut SimWorld,
    pid: PersonId,
    expected_kind: LifePathKind,
    target_step: u8,
) {
    if let Some(p) = world.person_mut(pid) {
        if let Some(ref mut lp) = p.life_path {
            if lp.kind == expected_kind && !lp.completed && lp.step <= target_step {
                p.prestige += 20;
                if target_step >= LIFE_PATH_TOTAL_STEPS {
                    lp.step = LIFE_PATH_TOTAL_STEPS;
                    lp.completed = true;
                    p.prestige += 60;
                } else {
                    lp.step = target_step + 1;
                }
            }
        }
    }
}

fn can_govern_town(world: &SimWorld, town_id: TownId) -> bool {
    let Some(actor) = world.inhabited_person else {
        return true; // God Mode
    };
    let Some(p) = world.person(actor) else {
        return false;
    };
    if !p.alive || p.age < 16 || matches!(p.activity, ActivityMode::Imprisoned { .. }) {
        return false;
    }
    let Some(barony) = world.town(town_id).map(|t| t.barony_title) else {
        return false;
    };
    let top = crate::titles::top_liege(world, barony);
    world.title(barony).is_some_and(|t| t.holder == Some(actor))
        || world.title(top).is_some_and(|t| t.holder == Some(actor))
        || crate::titles::regency_title(world, actor).is_some_and(|rt| rt == barony || rt == top)
}

fn target_in_ruler_jurisdiction(world: &SimWorld, ruler: PersonId, target: PersonId) -> bool {
    let Some(my_title) = crate::titles::primary_title(world, ruler)
        .or_else(|| crate::titles::regency_title(world, ruler))
    else {
        return false;
    };
    let my_top = crate::titles::top_liege(world, my_title);
    let Some(tp) = world.person(target) else {
        return false;
    };
    if matches!(tp.activity, ActivityMode::Imprisoned { captor_realm, .. } if captor_realm == my_top || captor_realm == my_title) {
        return true;
    }
    // Never allow unilateral arrest/exile of an independent foreign sovereign!
    if let Some(t_primary) = crate::titles::primary_title(world, target) {
        if crate::titles::top_liege(world, t_primary) != my_top {
            return false;
        }
    }
    crate::titles::town_top_realm(world, tp.home_town) == Some(my_top)
}

fn find_local_property_tile(world: &SimWorld, town_id: TownId, kind: BuildingKind) -> Option<(u16, u16)> {
    let town = world.town(town_id)?;
    let center = town.center;
    let land_id = town.landmass_id;
    if kind == BuildingKind::Dock {
        let (px, py) = town.port_tile?;
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let nx = px as i32 + dx;
            let ny = py as i32 + dy;
            if world.in_bounds(nx, ny) {
                let (ux, uy) = (nx as u16, ny as u16);
                let tile = world.tile(ux, uy);
                if crate::topology::is_passable_on_foot(world, ux, uy)
                    && tile.building.is_none()
                    && tile.wall == crate::types::WallKind::None
                    && tile.site.is_none()
                {
                    return Some((ux, uy));
                }
            }
        }
        return None;
    }
    for r in 1i32..=8 {
        for dx in -r..=r {
            for dy in -r..=r {
                let nx = center.0 as i32 + dx;
                let ny = center.1 as i32 + dy;
                if world.in_bounds(nx, ny) {
                    let (ux, uy) = (nx as u16, ny as u16);
                    let tile = world.tile(ux, uy);
                    if crate::topology::is_passable_on_foot(world, ux, uy)
                        && (land_id == 0 || crate::topology::landmass_at(world, ux, uy) == land_id)
                        && tile.terrain != TerrainKind::River
                        && tile.building.is_none()
                        && tile.wall == crate::types::WallKind::None
                        && tile.site.is_none()
                    {
                        return Some((ux, uy));
                    }
                }
            }
        }
    }
    None
}

fn handle_buy_or_commission_property(
    world: &mut SimWorld,
    town_id: TownId,
    kind: BuildingKind,
    existing_property: Option<PropertyId>,
) -> CommandResult {
    let Some(pid) = require_adult_inhabited(world) else {
        return CommandResult::err("Too young (under 16) or not inhabiting a character.");
    };
    if !world.town(town_id).is_some_and(|t| t.alive) {
        return CommandResult::err("Selected town is no longer active.");
    }
    if !has_visited_town(world, pid, town_id) {
        return CommandResult::err("You can only buy or commission property in your home town or a town you have visited.");
    }
    let wealth = world.person(pid).map(|p| p.wealth).unwrap_or(0);

    // Case A: Buy or upgrade an existing local property
    if let Some(prop_id) = existing_property {
        let Some(prop) = world.properties.get(prop_id.index()).cloned() else {
            return CommandResult::err("Unknown property.");
        };
        if prop.town_id != town_id {
            return CommandResult::err("That property is not located in the selected town.");
        }
        if prop.owner_id == Some(pid) {
            let cur_tier = world
                .buildings
                .get(prop.building_id.index())
                .map(|b| b.tier)
                .unwrap_or(1);
            if cur_tier >= 4 {
                return CommandResult::err("Property is already at maximum Tier 4.");
            }
            let upgrade_cost = 40u32 * (cur_tier as u32);
            if wealth < upgrade_cost {
                return CommandResult::err(format!("Upgrading requires {}g (have {}g).", upgrade_cost, wealth));
            }
            if let Some(p) = world.person_mut(pid) {
                p.wealth = p.wealth.saturating_sub(upgrade_cost);
                p.prestige += 15;
            }
            if let Some(b) = world.buildings.get_mut(prop.building_id.index()) {
                b.tier = (b.tier + 1).min(4);
            }
            if let Some(mp) = world.properties.get_mut(prop_id.index()) {
                mp.estimated_value = mp.estimated_value.saturating_add(upgrade_cost);
                mp.rent_per_season = mp.rent_per_season.saturating_add(4);
                if cur_tier + 1 >= 4 {
                    mp.is_noble_estate = true;
                }
            }
            advance_life_path_step(world, pid, LifePathKind::CraftAndMerchant, 2);
            return CommandResult::ok(format!(
                "Upgraded {} to Tier {} for {}g!",
                prop.kind.label(),
                cur_tier + 1,
                upgrade_cost
            ));
        }
        let price = prop.estimated_value.max(35);
        if wealth < price {
            return CommandResult::err(format!("Buying this property requires {}g (have {}g).", price, wealth));
        }
        if let Some(p) = world.person_mut(pid) {
            p.wealth = p.wealth.saturating_sub(price);
            if !p.owned_properties.contains(&prop_id) {
                p.owned_properties.push(prop_id);
            }
            p.prestige += 15;
        }
        if let Some(prev) = prop.owner_id {
            if let Some(pp) = world.person_mut(prev) {
                pp.wealth = pp.wealth.saturating_add(price);
                pp.owned_properties.retain(|&id| id != prop_id);
            }
        }
        if let Some(mp) = world.properties.get_mut(prop_id.index()) {
            mp.owner_id = Some(pid);
        }
        advance_life_path_step(world, pid, LifePathKind::CraftAndMerchant, 2);
        return CommandResult::ok(format!("Purchased {} for {}g!", prop.kind.label(), price));
    }

    // Case B: Commission a new building/property in this visited town (strictly respects can_build!)
    if let Err(reason) = crate::buildings::can_build(world, town_id, kind, 1, false) {
        return CommandResult::err(reason);
    }
    let cost: u32 = match kind {
        BuildingKind::FarmPlot | BuildingKind::Pasture => 35,
        BuildingKind::Dwelling => 45,
        BuildingKind::Kiln | BuildingKind::Weaver | BuildingKind::Apothecary => 55,
        BuildingKind::Smithy | BuildingKind::Tavern | BuildingKind::Windmill => 65,
        BuildingKind::Dock | BuildingKind::Granary => 70,
        BuildingKind::Market | BuildingKind::Library => 95,
        _ => 60,
    };
    if wealth < cost {
        return CommandResult::err(format!(
            "Commissioning a {} requires {}g (have {}g).",
            kind.label(),
            cost,
            wealth
        ));
    }
    let Some(tile) = find_local_property_tile(world, town_id, kind) else {
        return CommandResult::err("No free buildable tile available in this town.");
    };
    let bid = BuildingId(world.buildings.len() as u32);
    let prop_id = PropertyId(world.properties.len() as u32);
    world.buildings.push(Building {
        id: bid,
        town_id,
        kind,
        tier: 1,
        tile,
        condition: 100,
        property_id: Some(prop_id),
        crop_growth: 0,
        crop_kind: CropKind::Wheat,
        soil_health: 100,
        abandoned_years: 0,
        great_work: None,
    });
    let tidx = world.tile_idx(tile.0, tile.1);
    if tidx < world.tiles.len() {
        world.tiles[tidx].building = Some(bid);
    }
    world.properties.push(Property {
        id: prop_id,
        town_id,
        building_id: bid,
        kind,
        owner_id: Some(pid),
        tenants: Vec::new(),
        apprentices: Vec::new(),
        estimated_value: cost,
        rent_per_season: (cost / 8).max(4),
        is_noble_estate: false,
    });
    if let Some(p) = world.person_mut(pid) {
        p.wealth = p.wealth.saturating_sub(cost);
        p.owned_properties.push(prop_id);
        p.prestige += 18;
    }
    if let Some(tw) = world.town_mut(town_id) {
        tw.buildings.push(bid);
        tw.properties.push(prop_id);
        if kind == BuildingKind::Dock && tw.dock_tier == 0 {
            tw.dock_tier = 1;
        }
    }
    advance_life_path_step(world, pid, LifePathKind::CraftAndMerchant, 2);
    let tname = world.town(town_id).map(|t| t.name.clone()).unwrap_or_default();
    CommandResult::ok(format!("Commissioned a new {} in {} for {}g!", kind.label(), tname, cost))
}

fn find_adjacent_sea_tile(world: &SimWorld, town_id: TownId) -> Option<(u16, u16)> {
    let center = world.town(town_id)?.center;
    for r in 1i32..=8 {
        for dx in -r..=r {
            for dy in -r..=r {
                let nx = center.0 as i32 + dx;
                let ny = center.1 as i32 + dy;
                if world.in_bounds(nx, ny) {
                    let t = world.tile(nx as u16, ny as u16).terrain;
                    if matches!(t, TerrainKind::ShallowWater | TerrainKind::DeepOcean) {
                        return Some((nx as u16, ny as u16));
                    }
                }
            }
        }
    }
    None
}

fn handle_buy_personal_trade_ship(world: &mut SimWorld, town_id: TownId) -> CommandResult {
    let Some(pid) = require_adult_inhabited(world) else {
        return CommandResult::err("Too young (under 16) or not inhabiting a character.");
    };
    if !has_visited_town(world, pid, town_id) {
        return CommandResult::err("You can only commission a ship in your home town or a visited port.");
    }
    let Some(has_ocean) = world.town(town_id).filter(|t| t.alive).map(|t| t.has_ocean_access) else {
        return CommandResult::err("Unknown coastal town.");
    };
    if !has_ocean {
        return CommandResult::err("This inland town has no sea access.");
    }
    let cost = 75u32;
    let wealth = world.person(pid).map(|p| p.wealth).unwrap_or(0);
    if wealth < cost {
        return CommandResult::err(format!("Buying a Trade Cog requires {}g (have {}g).", cost, wealth));
    }
    let Some(sea_tile) = find_adjacent_sea_tile(world, town_id) else {
        return CommandResult::err("No navigable coastal water near this port.");
    };
    let realm_id = crate::titles::town_top_realm(world, town_id);
    let sid = ShipId(world.ships.iter().map(|s| s.id.0).max().map_or(0, |m| m + 1));
    world.ships.push(Ship {
        id: sid,
        kind: ShipKind::TradeCog,
        owner_town: Some(town_id),
        realm_id,
        captain_id: Some(pid),
        tile: sea_tile,
        prev_tile: sea_tile,
        target_tile: sea_tile,
        path: Vec::new(),
        hull: 100,
        cargo_good: None,
        cargo_amount: 0,
        target_town: None,
        blockading_town: None,
        carrying_army: None,
        carrying_settlers: Vec::new(),
        returning: false,
        active: true,
    });
    if let Some(p) = world.person_mut(pid) {
        p.wealth = p.wealth.saturating_sub(cost);
        p.prestige += 25;
    }
    if let Some(tw) = world.town_mut(town_id) {
        tw.fleet_roster.cogs = tw.fleet_roster.cogs.saturating_add(1);
    }
    world.counters.ships_built = world.counters.ships_built.saturating_add(1);
    advance_life_path_step(world, pid, LifePathKind::CraftAndMerchant, 2);
    let tname = world.town(town_id).map(|t| t.name.clone()).unwrap_or_default();
    CommandResult::ok(format!("Launched personal Trade Cog from {} for {}g!", tname, cost))
}

fn handle_enlist_in_watch_or_company(world: &mut SimWorld, town_id: TownId) -> CommandResult {
    let Some(pid) = require_adult_inhabited(world) else {
        return CommandResult::err("Too young (under 16) or not inhabiting a character.");
    };
    if !has_visited_town(world, pid, town_id) {
        return CommandResult::err("Visit this town before enlisting in its watch.");
    }
    let today = world.clock.total_days;
    if world
        .person(pid)
        .and_then(|p| p.cooldowns.get("enlist_watch").copied())
        .is_some_and(|exp| today < exp)
    {
        return CommandResult::err("You already drilled with the town watch recently (wait 2 seasons).");
    }
    let stipend = crate::economy::transfer_person_town_gold(world, pid, town_id, 6, false);
    if let Some(p) = world.person_mut(pid) {
        p.skills.combat = p.skills.combat.saturating_add(3).min(100);
        p.prestige += 8;
        p.cooldowns.insert("enlist_watch".to_string(), today.saturating_add(16));
        if matches!(p.role, SocialRole::Commoner { .. }) {
            p.role = SocialRole::Commoner {
                work: CommonerWork::Watchman,
            };
        }
    }
    if let Some(tw) = world.town_mut(town_id) {
        tw.garrison_strength = tw.garrison_strength.saturating_add(1).min(200);
    }
    advance_life_path_step(world, pid, LifePathKind::SwordAndAdventurer, 1);
    let tname = world.town(town_id).map(|t| t.name.clone()).unwrap_or_default();
    CommandResult::ok(format!(
        "Enlisted & drilled in the {} Watch (+3 Combat, +8 Prestige, +{}g pay).",
        tname, stipend
    ))
}

fn handle_found_adventurer_or_merc_band(world: &mut SimWorld, kind: CampKind) -> CommandResult {
    let Some(pid) = require_adult_inhabited(world) else {
        return CommandResult::err("Too young (under 16) or not inhabiting a character.");
    };
    if world.camps.iter().any(|c| c.active && c.leader_id == pid) {
        return CommandResult::err("You already lead an active band.");
    }
    let cost = 40u32;
    let (wealth, home) = world
        .person(pid)
        .map(|p| (p.wealth, p.home_town))
        .unwrap_or((0, TownId(0)));
    if wealth < cost {
        return CommandResult::err(format!("Founding a band requires {}g (have {}g).", cost, wealth));
    }
    let Some(camp_tile) = crate::politics::find_wilderness_offroad_camp_tile(world, home) else {
        return CommandResult::err("No suitable wilderness campsite found nearby.");
    };
    // Recruit 1..=3 living adult companions so camp always has 2..=4 members (`one_member_camps == 0`)
    let companions: Vec<PersonId> = world
        .town(home)
        .map(|tw| {
            tw.residents
                .iter()
                .copied()
                .filter(|&rid| {
                    rid != pid
                        && !crate::titles::is_sitting_ruler(world, rid)
                        && world.person(rid).is_some_and(|p| {
                            p.alive
                                && p.age >= 16
                                && !crate::people::is_imprisoned(world, rid)
                                && !world.camps.iter().any(|c| c.active && c.members.contains(&rid))
                        })
                })
                .take(3)
                .collect()
        })
        .unwrap_or_default();
    if companions.is_empty() {
        return CommandResult::err("Need at least one willing companion in town to found a band.");
    }
    let cid = CampId(world.camps.len() as u32);
    let outcast_kind = match kind {
        CampKind::MercenaryCompany => OutcastKind::Mercenary,
        CampKind::AdventurerBand => OutcastKind::Adventurer,
        CampKind::OutlawBand => OutcastKind::Outlaw,
    };
    let mut members = vec![pid];
    members.extend(companions);
    for &mid in &members {
        let mid_is_ruler = crate::titles::is_sitting_ruler(world, mid);
        if let Some(p) = world.person_mut(mid) {
            if mid == pid {
                p.wealth = p.wealth.saturating_sub(cost);
                p.prestige += 25;
            }
            if !mid_is_ruler {
                p.role = SocialRole::Outcast { kind: outcast_kind };
            }
            p.tile = camp_tile;
            p.prev_tile = camp_tile;
            p.activity = ActivityMode::InFieldMission {
                mission: FieldMission {
                    kind: FieldMissionKind::CampMarch(cid),
                    origin_town: home,
                    target_tile: camp_tile,
                    rations_days: 24,
                    camped_tonight: false,
                    sponsor_id: None,
                    returning_home: false,
                    path: Vec::new(),
                    discovered_towns: Vec::new(),
                },
            };
        }
        if outcast_kind == OutcastKind::Outlaw {
            if let Some(tw) = world.town_mut(home) {
                tw.residents.retain(|&r| r != mid);
            }
        }
    }
    let band_name = format!("{}'s Company", world.full_name(pid));
    world.camps.push(LandlessCamp {
        id: cid,
        name: band_name.clone(),
        kind,
        leader_id: pid,
        members,
        tile: camp_tile,
        target_tile: camp_tile,
        treasury: 30,
        rations_days: 24,
        hired_by: None,
        unpaid_seasons: 0,
        active_contract: None,
        active: true,
    });
    advance_life_path_step(world, pid, LifePathKind::SwordAndAdventurer, 3);
    CommandResult::ok(format!("Founded {} in the wilderness!", band_name))
}

fn handle_buy_mayor_charter_or_ennoblement(world: &mut SimWorld, town_id: TownId) -> CommandResult {
    let Some(pid) = require_adult_inhabited(world) else {
        return CommandResult::err("Too young (under 16) or not inhabiting a character.");
    };
    if !has_visited_town(world, pid, town_id) {
        return CommandResult::err("Visit this town before petitioning for a charter or ennoblement.");
    }
    let (wealth, prestige) = world
        .person(pid)
        .map(|p| (p.wealth, p.prestige))
        .unwrap_or((0, 0));
    let cost = if prestige >= 80 { 80 } else { 150 };
    if wealth < cost {
        return CommandResult::err(format!("Charter / Ennoblement requires {}g (have {}g).", cost, wealth));
    }
    if let Some(p) = world.person_mut(pid) {
        p.wealth = p.wealth.saturating_sub(cost);
        p.prestige += 50;
    }
    if !crate::titles::is_sitting_ruler(world, pid) {
        crate::people::ennoble_commoner_founder(world, pid, town_id);
    }
    advance_life_path_step(world, pid, LifePathKind::CraftAndMerchant, 5);
    let tname = world.town(town_id).map(|t| t.name.clone()).unwrap_or_default();
    CommandResult::ok(format!("Secured noble charter in {} for {}g!", tname, cost))
}

fn handle_go_on_pilgrimage(world: &mut SimWorld, target_town: TownId) -> CommandResult {
    let Some(pid) = require_adult_inhabited(world) else {
        return CommandResult::err("Too young (under 16) or not inhabiting a character.");
    };
    let Some((dest_center, dest_name)) = world
        .town(target_town)
        .filter(|t| t.alive)
        .map(|t| (t.center, t.name.clone()))
    else {
        return CommandResult::err("Pilgrimage destination is not a living town.");
    };
    let home = world.person(pid).map(|p| p.home_town).unwrap_or(TownId(0));
    if !crate::travel::start_field_mission(
        world,
        pid,
        FieldMissionKind::Pilgrimage(target_town),
        home,
        dest_center,
        None,
    ) {
        return CommandResult::err("Unable to depart on pilgrimage right now.");
    }
    if let Some(p) = world.person_mut(pid) {
        p.prestige += 15;
    }
    world.divine_favour = world.divine_favour.saturating_add(4).min(500);
    advance_life_path_step(world, pid, LifePathKind::Faith, 1);
    CommandResult::ok(format!("Set out on foot on a pilgrimage to {}!", dest_name))
}

fn handle_tend_plague_or_preach(world: &mut SimWorld, town_id: TownId) -> CommandResult {
    let Some(pid) = require_adult_inhabited(world) else {
        return CommandResult::err("Too young (under 16) or not inhabiting a character.");
    };
    if !has_visited_town(world, pid, town_id) {
        return CommandResult::err("Travel to this town first to tend the sick or preach.");
    }
    let today = world.clock.total_days;
    if world
        .person(pid)
        .and_then(|p| p.cooldowns.get("tend_preach").copied())
        .is_some_and(|exp| today < exp)
    {
        return CommandResult::err("You have already preached and tended the sick this season.");
    }
    if let Some(p) = world.person_mut(pid) {
        p.cooldowns.insert("tend_preach".to_string(), today.saturating_add(8));
    }
    let year = world.clock.year;
    let faith_opt = world
        .person(pid)
        .and_then(|p| p.faith_id)
        .or_else(|| world.town(town_id).and_then(|t| t.faith_id));
    if let Some(tw) = world.town_mut(town_id) {
        tw.plague_severity = tw.plague_severity.saturating_sub(12);
        tw.unrest = tw.unrest.saturating_sub(8);
    }
    if let Some(fid) = faith_opt {
        if let Some(f) = world.faiths.get_mut(fid.index()) {
            f.fervor = f.fervor.saturating_add(4).min(100);
        }
    }
    if let Some(p) = world.person_mut(pid) {
        p.blessed_until_year = Some(year.saturating_add(5));
        p.prestige += 15;
        p.skills.scholarship = p.skills.scholarship.saturating_add(3).min(100);
    }
    world.divine_favour = world.divine_favour.saturating_add(3).min(500);
    advance_life_path_step(world, pid, LifePathKind::Faith, 2);
    let tname = world.town(town_id).map(|t| t.name.clone()).unwrap_or_default();
    CommandResult::ok(format!("Preached and tended the afflicted in {} (+3 Divine Favour).", tname))
}

fn handle_found_or_join_order(world: &mut SimWorld, town_id: TownId) -> CommandResult {
    let Some(pid) = require_adult_inhabited(world) else {
        return CommandResult::err("Too young (under 16) or not inhabiting a character.");
    };
    if !has_visited_town(world, pid, town_id) {
        return CommandResult::err("Travel to this town first to join or found an order.");
    }
    let faith_opt = world
        .person(pid)
        .and_then(|p| p.faith_id)
        .or_else(|| world.town(town_id).and_then(|t| t.faith_id));
    let Some(fid) = faith_opt else {
        return CommandResult::err("No established faith here to found or join an order.");
    };
    if let Some(ord) = world.orders.iter_mut().find(|o| o.faith_id == fid) {
        ord.members.insert(pid);
        let oname = ord.name.clone();
        advance_life_path_step(world, pid, LifePathKind::Faith, 3);
        return CommandResult::ok(format!("Joined {}!", oname));
    }
    let fname = world
        .faith(fid)
        .map(|f| f.name.clone())
        .unwrap_or_else(|| "the Faithful".to_string());
    let oname = format!("Abbey Order of {}", fname);
    let oid = OrderId(world.orders.len() as u32);
    let mut members = BTreeSet::new();
    members.insert(pid);
    world.orders.push(HolyOrder {
        id: oid,
        name: oname.clone(),
        kind: OrderKind::MonasticScholars,
        faith_id: fid,
        grandmaster: Some(pid),
        commandery_town: town_id,
        members,
        troops: 20,
        treasury: 50,
    });
    if !crate::titles::is_sitting_ruler(world, pid) {
        crate::people::promote_to_ruler_or_noble(
            world,
            pid,
            SocialRole::Clergy {
                faith: fid,
                is_head: false,
            },
        );
    }
    advance_life_path_step(world, pid, LifePathKind::Faith, 3);
    CommandResult::ok(format!("Founded {}!", oname))
}

fn handle_found_inland_colony(
    world: &mut SimWorld,
    site: (u16, u16),
    origin: FoundingOrigin,
) -> CommandResult {
    let Some(pid) = require_adult_inhabited(world) else {
        return CommandResult::err("Too young (under 16) or not inhabiting a character.");
    };
    if !world.in_bounds(site.0 as i32, site.1 as i32)
        || !crate::topology::is_passable_on_foot(world, site.0, site.1)
        || world.tile(site.0, site.1).terrain == TerrainKind::River
    {
        return CommandResult::err("Chosen site is not walkable dry land.");
    }
    for tw in &world.towns {
        if tw.alive && tw.center.0.abs_diff(site.0).max(tw.center.1.abs_diff(site.1)) < MIN_TOWN_SPACING {
            return CommandResult::err("Site is too close to an existing settlement.");
        }
    }
    let home = world.person(pid).map(|p| p.home_town).unwrap_or(TownId(0));
    let home_lm = world.town(home).map(|t| t.landmass_id).unwrap_or(0);
    let site_lm = crate::topology::landmass_at(world, site.0, site.1);
    let is_overseas = origin == FoundingOrigin::OverseasColony || (home_lm != 0 && site_lm != 0 && home_lm != site_lm);

    let cost = 50u32;
    let paid_personal = world.person(pid).is_some_and(|p| p.wealth >= cost);
    let paid_treasury = !paid_personal
        && crate::titles::is_sitting_ruler(world, pid)
        && world.town(home).is_some_and(|t| t.treasury >= cost);
    if !paid_personal && !paid_treasury {
        return CommandResult::err(format!("Launching a colony expedition requires {}g.", cost));
    }

    let volunteers: Vec<PersonId> = world
        .town(home)
        .map(|t| {
            let max_take = t.residents.len().saturating_sub(4).min(4);
            t.residents
                .iter()
                .copied()
                .filter(|&vid| {
                    vid != pid
                        && !crate::titles::is_sitting_ruler(world, vid)
                        && world.person(vid).is_some_and(|p| {
                            p.alive
                                && (16..=52).contains(&p.age)
                                && matches!(p.activity, ActivityMode::InTown { .. })
                        })
                })
                .take(max_take)
                .collect()
        })
        .unwrap_or_default();
    if volunteers.len() < 3 {
        return CommandResult::err("Home town needs more available settlers to launch an expedition.");
    }

    if is_overseas {
        let port_ok = world
            .town(home)
            .is_some_and(|t| t.has_ocean_access && t.dock_tier >= 1 && t.known_techs.contains(&TechId::Sailing));
        if !port_ok {
            return CommandResult::err("Overseas colony requires a coastal port with Sailing.");
        }
        let Some(port_sea) = world
            .town(home)
            .and_then(|t| t.port_tile.or(Some(t.center)))
            .and_then(|pt| crate::maritime::find_nearby_sea_tile(world, pt))
        else {
            return CommandResult::err("No navigable harbour waters at home town.");
        };
        let Some(goal_sea) = crate::maritime::find_nearby_sea_tile(world, site) else {
            return CommandResult::err("Selected overseas site has no adjacent navigable coast.");
        };
        if paid_personal {
            if let Some(p) = world.person_mut(pid) {
                p.wealth = p.wealth.saturating_sub(cost);
            }
        } else if let Some(tw) = world.town_mut(home) {
            tw.treasury = tw.treasury.saturating_sub(cost);
        }
        let realm_id = crate::titles::town_top_realm(world, home);
        let sid = ShipId(world.ships.len() as u32);
        for &vid in &volunteers {
            if let Some(t) = world.town_mut(home) {
                t.residents.retain(|&id| id != vid);
            }
            if let Some(p) = world.person_mut(vid) {
                p.tile = port_sea;
                p.activity = ActivityMode::AtSea { ship_id: sid };
            }
        }
        world.ships.push(Ship {
            id: sid,
            kind: ShipKind::TroopTransport,
            owner_town: Some(home),
            realm_id,
            captain_id: None,
            tile: port_sea,
            prev_tile: port_sea,
            target_tile: goal_sea,
            path: Vec::new(),
            hull: 100,
            cargo_good: None,
            cargo_amount: 0,
            target_town: None,
            blockading_town: None,
            carrying_army: None,
            carrying_settlers: volunteers.clone(),
            returning: false,
            active: true,
        });
        world.counters.ships_built = world.counters.ships_built.saturating_add(1);
        return CommandResult::ok(format!(
            "Launched colonial ship carrying {} settlers toward ({}, {})!",
            volunteers.len(),
            site.0,
            site.1
        ));
    }

    // Overland dispatch: confirm dispatch succeeds BEFORE burning 50g!
    let mut dispatched = 0usize;
    for vid in volunteers {
        if crate::travel::start_field_mission(
            world,
            vid,
            FieldMissionKind::SettlerExpedition,
            home,
            site,
            Some(pid),
        ) {
            dispatched += 1;
        }
    }
    if dispatched == 0 {
        return CommandResult::err("Could not dispatch settler expedition (town may be under siege).");
    }
    if paid_personal {
        if let Some(p) = world.person_mut(pid) {
            p.wealth = p.wealth.saturating_sub(cost);
        }
    } else if let Some(tw) = world.town_mut(home) {
        tw.treasury = tw.treasury.saturating_sub(cost);
    }
    if let Some(tw) = world.town_mut(home) {
        if !tw.charted_inland_sites.iter().any(|&(sx, sy, _)| sx == site.0 && sy == site.1) {
            tw.charted_inland_sites.push((site.0, site.1, origin));
        }
    }
    CommandResult::ok(format!(
        "Dispatched {} settlers on foot to establish {} at ({}, {})!",
        dispatched,
        origin.label(),
        site.0,
        site.1
    ))
}

fn handle_signature_realm_order(
    world: &mut SimWorld,
    order: SignatureOrderKind,
    target_town: Option<TownId>,
    target_person: Option<PersonId>,
) -> CommandResult {
    let Some(pid) = require_adult_inhabited(world) else {
        return CommandResult::err("Too young (under 16) or not inhabiting a ruler.");
    };
    let Some(my_title) = crate::titles::primary_title(world, pid) else {
        return CommandResult::err("Only a sitting ruler can issue Signature Realm Orders.");
    };
    let my_top = crate::titles::top_liege(world, my_title);
    let Some(cap) = crate::titles::realm_capital_town(world, my_top) else {
        return CommandResult::err("Your realm has no living capital.");
    };
    let cost: u32 = match order {
        SignatureOrderKind::HonorDuelLeadership => 25,
        SignatureOrderKind::SponsorMissionaryVoyage => 35,
        SignatureOrderKind::SenateElectionBribe => 40,
        SignatureOrderKind::ExcommunicateRuler => 45,
        SignatureOrderKind::CharterTradeEnclave | SignatureOrderKind::ClanRaidingExpedition => 50,
        SignatureOrderKind::HirePrivateers => 60,
    };
    let cap_treasury = world.town(cap).map(|t| t.treasury).unwrap_or(0);
    let p_wealth = world.person(pid).map(|p| p.wealth).unwrap_or(0);
    if cap_treasury < cost && p_wealth < cost {
        return CommandResult::err(format!("{} requires {}g in crown treasury or personal gold.", order.label(), cost));
    }
    let deduct_cost = |w: &mut SimWorld| {
        if w.town(cap).is_some_and(|t| t.treasury >= cost) {
            if let Some(tw) = w.town_mut(cap) {
                tw.treasury = tw.treasury.saturating_sub(cost);
            }
        } else if let Some(p) = w.person_mut(pid) {
            p.wealth = p.wealth.saturating_sub(cost);
        }
    };
    let cap_tile = world.town(cap).map(|t| t.center).unwrap_or((4, 4));

    match order {
        SignatureOrderKind::SenateElectionBribe => {
            let gov = world.title(my_top).map(|t| t.government);
            let has_assembly = matches!(
                gov,
                Some(GovernmentForm::MaritimeRepublic | GovernmentForm::FreeCharteredCity)
            ) || world.town(cap).is_some_and(|t| {
                t.known_techs.contains(&TechId::Parliamentarism)
                    || t.known_techs.contains(&TechId::Constitutionalism)
            });
            if !has_assembly {
                return CommandResult::err("Senate Patronage requires a Republic, Free City, or Parliamentarism.");
            }
            let today = world.clock.total_days;
            if world
                .person(pid)
                .and_then(|p| p.cooldowns.get("senate_bribe").copied())
                .is_some_and(|exp| today < exp)
            {
                return CommandResult::err("Senate patronage already distributed this year (1-year cooldown).");
            }
            deduct_cost(world);
            if let Some(p) = world.person_mut(pid) {
                p.cooldowns.insert("senate_bribe".to_string(), today.saturating_add(32));
            }
            if let Some(rt) = world.title_mut(my_top) {
                rt.legitimacy = rt.legitimacy.saturating_add(12).min(100);
            }
            if let Some(tw) = world.town_mut(cap) {
                tw.unrest = tw.unrest.saturating_sub(10);
            }
            let expires = Some(world.clock.year + 10);
            let voters: Vec<PersonId> = world
                .town(cap)
                .map(|t| t.residents.iter().copied().filter(|&r| r != pid).take(8).collect())
                .unwrap_or_default();
            for v in voters {
                push_opinion(world, v, pid, "Senate Patronage", 15, expires);
            }
            CommandResult::ok("Distributed Senate patronage (+12 Legitimacy, -10 Unrest, +15 Court Opinion).")
        }
        SignatureOrderKind::CharterTradeEnclave => {
            let Some(dest) = target_town.filter(|&t| t != cap && world.town(t).is_some_and(|tw| tw.alive)) else {
                return CommandResult::err("Select another living town for the Trade Enclave.");
            };
            if !crate::diplomacy::can_towns_interact(world, cap, dest, true, false) {
                return CommandResult::err("Target town is undiscovered or unreachable.");
            }
            if let Some(dest_realm) = crate::titles::town_top_realm(world, dest) {
                if crate::war::are_realms_at_war(world, my_top, dest_realm) {
                    return CommandResult::err("Cannot charter a Trade Enclave while at war with that realm.");
                }
            }
            let same_land = world.town(cap).zip(world.town(dest)).is_some_and(|(a, b)| {
                a.landmass_id != 0 && a.landmass_id == b.landmass_id
            });
            deduct_cost(world);
            if let Some(dest_realm) = crate::titles::town_top_realm(world, dest) {
                if dest_realm != my_top {
                    let _ = crate::diplomacy::form_pact(world, my_top, dest_realm, PactKind::TradeCharter);
                }
            }
            if let Some(tw) = world.town_mut(cap) {
                tw.trade_partners.insert(dest);
            }
            if let Some(tw) = world.town_mut(dest) {
                tw.trade_partners.insert(cap);
            }
            let dispatched = if same_land {
                crate::trade::dispatch_caravan(world, cap, dest).is_some()
            } else {
                false
            };
            let dname = world.town(dest).map(|t| t.name.clone()).unwrap_or_default();
            if dispatched {
                CommandResult::ok(format!("Chartered Trade Enclave with {} and dispatched a merchant caravan!", dname))
            } else {
                CommandResult::ok(format!("Chartered Trade Enclave with {} (sea/partner route opened)!", dname))
            }
        }
        SignatureOrderKind::HirePrivateers => {
            let Some(sea_tile) = find_adjacent_sea_tile(world, cap) else {
                return CommandResult::err("Requires a coastal capital with sea access to launch privateers.");
            };
            deduct_cost(world);
            let target_tile = target_town
                .and_then(|t| find_adjacent_sea_tile(world, t))
                .unwrap_or(sea_tile);
            let sid = ShipId(world.ships.iter().map(|s| s.id.0).max().map_or(0, |m| m + 1));
            world.ships.push(Ship {
                id: sid,
                kind: ShipKind::CorsairRaider,
                owner_town: Some(cap),
                realm_id: Some(my_top),
                captain_id: None,
                tile: sea_tile,
                prev_tile: sea_tile,
                target_tile,
                path: Vec::new(),
                hull: 100,
                cargo_good: None,
                cargo_amount: 0,
                target_town,
                blockading_town: None,
                carrying_army: None,
                carrying_settlers: Vec::new(),
                returning: false,
                active: true,
            });
            world.counters.ships_built = world.counters.ships_built.saturating_add(1);
            CommandResult::ok("Commissioned Corsair Privateers to raid hostile sea lanes!")
        }
        SignatureOrderKind::ClanRaidingExpedition => {
            let Some(dest) = target_town.filter(|&t| t != cap && world.town(t).is_some_and(|tw| tw.alive)) else {
                return CommandResult::err("Select a target town for the Clan Raiding Expedition.");
            };
            let Some(camp_tile) = crate::politics::find_wilderness_offroad_camp_tile(world, cap) else {
                return CommandResult::err("No staging ground available outside capital.");
            };
            let fighters: Vec<PersonId> = world
                .town(cap)
                .map(|t| {
                    t.residents
                        .iter()
                        .copied()
                        .filter(|&r| {
                            r != pid
                                && !crate::titles::is_sitting_ruler(world, r)
                                && world.person(r).is_some_and(|p| p.alive && p.age >= 16)
                        })
                        .take(3)
                        .collect()
                })
                .unwrap_or_default();
            if fighters.len() < 2 {
                return CommandResult::err("Not enough free fighters in capital to form a raiding band.");
            }
            deduct_cost(world);
            let dest_tile = world.town(dest).map(|t| t.center).unwrap_or(camp_tile);
            let cid = CampId(world.camps.len() as u32);
            let leader = fighters[0];
            let raid_path =
                crate::topology::find_land_route(world, camp_tile, dest_tile).unwrap_or_default();
            for &fid in &fighters {
                if let Some(p) = world.person_mut(fid) {
                    p.tile = camp_tile;
                    p.prev_tile = camp_tile;
                    p.activity = ActivityMode::InFieldMission {
                        mission: FieldMission {
                            kind: FieldMissionKind::CampMarch(cid),
                            origin_town: cap,
                            target_tile: dest_tile,
                            rations_days: 24,
                            camped_tonight: false,
                            sponsor_id: Some(pid),
                            returning_home: false,
                            path: raid_path.clone(),
                            discovered_towns: Vec::new(),
                        },
                    };
                }
            }
            let dname = world.town(dest).map(|t| t.name.clone()).unwrap_or_default();
            world.camps.push(LandlessCamp {
                id: cid,
                name: format!("Clan Raiders of {}", dname),
                kind: CampKind::AdventurerBand,
                leader_id: leader,
                members: fighters,
                tile: camp_tile,
                target_tile: dest_tile,
                treasury: 30,
                rations_days: 24,
                hired_by: Some(my_top),
                unpaid_seasons: 0,
                active_contract: None,
                active: true,
            });
            CommandResult::ok(format!("Launched Clan Raiding Expedition marching toward {}!", dname))
        }
        SignatureOrderKind::HonorDuelLeadership => {
            let opp = target_person
                .filter(|&op| op != pid && world.person(op).is_some_and(|p| p.alive && p.age >= 16))
                .or_else(|| {
                    world.town(cap).and_then(|t| {
                        t.residents.iter().copied().find(|&r| {
                            r != pid && world.person(r).is_some_and(|p| p.alive && p.age >= 16)
                        })
                    })
                });
            let Some(opponent) = opp else {
                return CommandResult::err("No eligible adult challenger for an Honor Duel.");
            };
            deduct_cost(world);
            crate::people::resolve_honor_duel(world, pid, opponent);
            if let Some(rt) = world.title_mut(my_top) {
                rt.legitimacy = rt.legitimacy.saturating_add(8).min(100);
            }
            CommandResult::ok(format!("Fought a public Honor Duel against {}!", world.full_name(opponent)))
        }
        SignatureOrderKind::ExcommunicateRuler => {
            let victim = target_person
                .filter(|&v| v != pid && world.person(v).is_some_and(|p| p.alive))
                .or_else(|| {
                    target_town
                        .and_then(|t| crate::titles::town_top_realm(world, t))
                        .and_then(|r| world.title(r))
                        .and_then(|t| t.holder)
                        .filter(|&v| v != pid)
                });
            let Some(vid) = victim else {
                return CommandResult::err("Select a rival ruler or target town to excommunicate.");
            };
            deduct_cost(world);
            if let Some(vt) = crate::titles::primary_title(world, vid) {
                if let Some(t) = world.title_mut(vt) {
                    t.legitimacy = t.legitimacy.saturating_sub(20);
                }
            }
            let expires = Some(world.clock.year + 15);
            push_opinion(world, vid, pid, "Excommunicated Me", -45, expires);
            let vname = world.full_name(vid);
            crate::chronicle::log_chronicle(
                world,
                ChronicleCategory::Faith,
                true,
                format!("{} was publicly excommunicated!", vname),
                "Clerical condemnation stripped royal legitimacy and stirred pious outrage.".to_string(),
                Some(cap),
                Some(cap_tile),
                vec![pid, vid],
                None,
            );
            CommandResult::ok(format!("Pronounced Excommunication upon {} (-20 Legitimacy)!", vname))
        }
        SignatureOrderKind::SponsorMissionaryVoyage => {
            let Some(dest) = target_town.filter(|&t| t != cap && world.town(t).is_some_and(|tw| tw.alive)) else {
                return CommandResult::err("Select a destination town for the Missionary Voyage.");
            };
            deduct_cost(world);
            let dest_tile = world.town(dest).map(|t| t.center).unwrap_or(cap_tile);
            let missionary = world.town(cap).and_then(|t| {
                t.residents.iter().copied().find(|&r| {
                    r != pid
                        && !crate::titles::is_sitting_ruler(world, r)
                        && world.person(r).is_some_and(|p| {
                            p.alive && p.age >= 16 && matches!(p.activity, ActivityMode::InTown { .. })
                        })
                })
            });
            if let Some(mid) = missionary {
                let _ = crate::travel::start_field_mission(
                    world,
                    mid,
                    FieldMissionKind::Pilgrimage(dest),
                    cap,
                    dest_tile,
                    Some(pid),
                );
            }
            world.divine_favour = world.divine_favour.saturating_add(5).min(500);
            let dname = world.town(dest).map(|t| t.name.clone()).unwrap_or_default();
            CommandResult::ok(format!("Sponsored Missionary Voyage to {} (+5 Divine Favour)!", dname))
        }
    }
}

/// Returns living powerful vassals of `realm_id` who are not currently seated on the council
/// (incurring the `-25/-30 Wants seat on council` snub penalty), for UI council panels.
pub fn council_snubbed_vassals(world: &SimWorld, realm_id: TitleId) -> Vec<PersonId> {
    let top = crate::titles::top_liege(world, realm_id);
    let council = match world.title(top) {
        Some(t) => &t.council,
        None => return Vec::new(),
    };
    let mut seen = BTreeSet::new();
    let mut snubbed = Vec::new();
    for vt in crate::titles::realm_vassal_titles(world, top) {
        if let Some(vh) = world.title(vt).and_then(|t| t.holder) {
            if seen.insert(vh)
                && crate::politics::is_powerful_vassal(world, top, vh)
                && !council.contains(vh)
            {
                snubbed.push(vh);
            }
        }
    }
    snubbed
}

/// Returns all active schemes currently orchestrated by `person_id`, for UI intrigue panels.
pub fn active_schemes_for_person(world: &SimWorld, person_id: PersonId) -> Vec<SchemeId> {
    world
        .schemes
        .iter()
        .filter(|s| s.active && s.owner_id == person_id)
        .map(|s| s.id)
        .collect()
}

fn require_adult_inhabited(world: &SimWorld) -> Option<PersonId> {
    let pid = world.inhabited_person?;
    let p = world.person(pid)?;
    if p.alive && p.age >= 16 {
        Some(pid)
    } else {
        None
    }
}

/// Walks the inhabited character cleanly toward `(x, y)` on foot-passable land,
/// respecting hard siege lockdowns and exile exclusion (`water_walking_entities == 0`).
fn handle_walk_to_tile(world: &mut SimWorld, x: u16, y: u16) -> CommandResult {
    let Some(pid) = world.inhabited_person else {
        return CommandResult::err("Inhabit a character first to walk.");
    };
    let Some((alive, home_town, exiled_from, activity)) = world
        .person(pid)
        .map(|p| (p.alive, p.home_town, p.exiled_from, p.activity.clone()))
    else {
        return CommandResult::err("Inhabited character not found.");
    };
    if !alive {
        return CommandResult::err("Deceased characters cannot walk.");
    }
    if matches!(activity, ActivityMode::Imprisoned { .. }) {
        return CommandResult::err("Cannot walk while imprisoned.");
    }
    if !world.in_bounds(x as i32, y as i32) || !crate::topology::is_passable_on_foot(world, x, y) {
        return CommandResult::err("Destination tile is not walkable land.");
    }
    if let Some(bf) = exiled_from {
        if crate::travel::is_inside_town_perimeter(world, bf, (x, y)) {
            return CommandResult::err("You are banished from entering that town.");
        }
    }
    if crate::siege::is_civilian_blocked_by_siege(world, home_town)
        && !crate::travel::is_inside_town_perimeter(world, home_town, (x, y))
    {
        return CommandResult::err("Town gates are locked under siege.");
    }

    // If inside home town core, step immediately inside town; otherwise dispatch self-sufficient field travel!
    let cur = world.person(pid).map(|p| p.tile).unwrap_or((x, y));
    let cur_lm = world
        .topology
        .landmass_id
        .get(world.tile_idx(cur.0, cur.1))
        .copied()
        .unwrap_or(0);
    let dst_lm = world
        .topology
        .landmass_id
        .get(world.tile_idx(x, y))
        .copied()
        .unwrap_or(0);
    if cur_lm != 0 && dst_lm != 0 && cur_lm != dst_lm {
        return CommandResult::err("Cannot walk across open ocean; destination is on another landmass.");
    }

    if crate::travel::chebyshev_dist(cur, (x, y)) <= 6 {
        // Build a short walkable tile-by-tile path for smooth sub-tile visual walking!
        let mut path = Vec::new();
        let mut step_pos = cur;
        for _ in 0..8 {
            if step_pos == (x, y) {
                break;
            }
            if let Some(next) =
                crate::travel::step_one_land_tile(world, step_pos, (x, y), false, exiled_from)
            {
                if next == step_pos {
                    break;
                }
                path.push(next);
                step_pos = next;
            } else {
                break;
            }
        }
        let final_tile = path.last().copied().unwrap_or(cur);
        if let Some(p) = world.person_mut(pid) {
            p.prev_tile = p.tile;
            p.tile = final_tile;
            p.walk_target = Some((x, y));
            p.walk_path = path;
        }
        CommandResult::ok(format!("Walked to ({}, {}).", final_tile.0, final_tile.1))
    } else if crate::travel::start_field_mission(
        world,
        pid,
        FieldMissionKind::LandExplore,
        home_town,
        (x, y),
        None,
    ) {
        CommandResult::ok(format!("Setting out on foot toward ({}, {}).", x, y))
    } else {
        CommandResult::err("Unable to begin journey to that tile.")
    }
}

fn handle_execute_interaction(
    world: &mut SimWorld,
    target: PersonId,
    kind: InteractionKind,
    use_hook: Option<HookId>,
) -> CommandResult {
    let Some(actor) = world.inhabited_person else {
        return CommandResult::err("Inhabit a character first.");
    };
    if world.person(actor).is_some_and(|p| p.age < 16) {
        return CommandResult::err("Too young (under 16).");
    }
    let is_ruler_only = matches!(
        kind,
        InteractionKind::AppointCouncil
            | InteractionKind::DismissCouncil
            | InteractionKind::GrantTitle
            | InteractionKind::RevokeTitle
            | InteractionKind::ModifyFeudalContract
            | InteractionKind::Imprison
            | InteractionKind::Execute
            | InteractionKind::BanishExile
            | InteractionKind::Pardon
            | InteractionKind::EnnobleOrKnight
    );
    let actor_is_ruler = world
        .person(actor)
        .is_some_and(|p| matches!(p.role, SocialRole::Ruler { .. }))
        && (crate::titles::primary_title(world, actor).is_some()
            || crate::titles::regency_title(world, actor).is_some());
    if is_ruler_only && !actor_is_ruler {
        return CommandResult::err("Requires sitting Ruler rank.");
    }

    let options = get_targeted_interactions(world, actor, target);
    let Some(opt) = options.into_iter().find(|o| o.kind == kind) else {
        return CommandResult::err("Interaction not available for that target.");
    };
    if !opt.enabled {
        return CommandResult::err(
            opt.disabled_reason
                .unwrap_or_else(|| "Interaction currently unavailable.".to_string()),
        );
    }

    // Jurisdiction check for Ruler-only Feudal & Civic actions (P0-5: cannot arrest foreign emperors!)
    if is_ruler_only && !target_in_ruler_jurisdiction(world, actor, target) {
        return CommandResult::err("Target lies outside your realm's jurisdiction.");
    }

    // Compute exact acceptance chance WITHOUT double-counting the hook already previewed in opt.acceptance_pct!
    let preview_hook_bonus: i16 = opt
        .can_use_hook
        .and_then(|hid| world.hooks.get(hid.index()))
        .map(|h| if h.strength == HookStrength::Strong { 55 } else { 25 })
        .unwrap_or(0);
    let mut using_valid_hook = false;
    if let Some(hid) = use_hook {
        if world
            .hooks
            .get(hid.index())
            .is_some_and(|h| !h.spent && h.holder_id == actor && h.target_id == target)
        {
            using_valid_hook = true;
        }
    }

    if let Some(acc) = opt.acceptance_pct {
        let adjusted = if using_valid_hook {
            acc
        } else {
            acc - preview_hook_bonus
        };
        let final_acc = adjusted.clamp(5, 100) as u32;
        if !world.rng.chance_pct(final_acc) {
            return CommandResult::ok(format!(
                "{} politely declined your {} proposal ({}% chance).",
                world.full_name(target),
                opt.label,
                final_acc
            ));
        }
    }

    if using_valid_hook {
        if let Some(hid) = use_hook {
            if let Some(h) = world.hooks.get_mut(hid.index()) {
                h.spent = true;
            }
        }
    }

    // Deduct gold cost & apply trait-matched Stress only after acceptance passes!
    if opt.gold_cost > 0 {
        if let Some(a) = world.person_mut(actor) {
            a.wealth = a.wealth.saturating_sub(opt.gold_cost);
        }
    }
    if opt.stress_delta != 0 {
        if let Some(a) = world.person_mut(actor) {
            if opt.stress_delta > 0 {
                a.stress = a.stress.saturating_add(opt.stress_delta as u8).min(100);
            } else {
                a.stress = a.stress.saturating_sub((-opt.stress_delta) as u8);
            }
        }
    }

    let tname = world.full_name(target);
    let aname = world.full_name(actor);
    let expires = Some(world.clock.year + 10);

    match kind {
        InteractionKind::Sway => {
            push_opinion(world, target, actor, "Swayed", 15, expires);
            CommandResult::ok(format!("Swayed {} (+15 opinion).", tname))
        }
        InteractionKind::Befriend => {
            set_mutual_relation(world, actor, target, RelationshipKind::Friend);
            push_opinion(world, target, actor, "New Friendship", 25, expires);
            CommandResult::ok(format!("Befriended {}.", tname))
        }
        InteractionKind::Seduce => {
            set_mutual_relation(world, actor, target, RelationshipKind::Lover);
            push_opinion(world, target, actor, "Secret Romance", 30, expires);
            CommandResult::ok(format!("Won the heart of {}.", tname))
        }
        InteractionKind::GiftGold => {
            if let Some(t) = world.person_mut(target) {
                t.wealth = t.wealth.saturating_add(opt.gold_cost);
            }
            push_opinion(world, target, actor, "Generous Gift", 22, expires);
            CommandResult::ok(format!("Gifted {}g to {}.", opt.gold_cost, tname))
        }
        InteractionKind::InviteToFeast => {
            push_opinion(world, target, actor, "Hosted Feast", 18, expires);
            if let Some(a) = world.person_mut(actor) {
                a.stress = a.stress.saturating_sub(15);
            }
            CommandResult::ok(format!("Feasted with {} (-15 Stress, +18 opinion).", tname))
        }
        InteractionKind::ChallengeDuel => {
            let a_pwr = world
                .person(actor)
                .map(|p| p.skills.combat as u32 + crate::mystic::person_combat_bonus(world, actor) as u32)
                .unwrap_or(20)
                + world.rng.gen_range_u32(0, 35);
            let t_pwr = world
                .person(target)
                .map(|p| p.skills.combat as u32 + crate::mystic::person_combat_bonus(world, target) as u32)
                .unwrap_or(20)
                + world.rng.gen_range_u32(0, 35);
            if a_pwr >= t_pwr {
                if let Some(a) = world.person_mut(actor) {
                    a.prestige += 30;
                    a.skills.combat = a.skills.combat.saturating_add(2).min(100);
                }
                if let Some(t) = world.person_mut(target) {
                    t.health = t.health.saturating_sub(25).max(10);
                }
                CommandResult::ok(format!("Victory! You bested {} in an honour duel (+30 prestige).", tname))
            } else {
                if let Some(a) = world.person_mut(actor) {
                    a.health = a.health.saturating_sub(20).max(15);
                }
                CommandResult::ok(format!("{} bested you in the honour duel.", tname))
            }
        }
        InteractionKind::InsultDenounce => {
            set_mutual_relation(world, actor, target, RelationshipKind::Rival);
            push_opinion(world, target, actor, "Publicly Denounced", -35, expires);
            CommandResult::ok(format!("Denounced {} as a rival.", tname))
        }
        InteractionKind::SwearVengeance => {
            if let Some(a) = world.person_mut(actor) {
                a.relations.insert(target, RelationshipKind::SwornVengeance);
            }
            push_opinion(world, target, actor, "Sworn Vengeance", -45, None);
            crate::people::add_memory_dedup(
                world,
                actor,
                format!("sworn_vengeance_{}", target.0),
                format!("Swore eternal vengeance against {}", tname),
                Some(target),
            );
            CommandResult::ok(format!("Swore vengeance against {}.", tname))
        }
        InteractionKind::TradeGoods => {
            let today = world.clock.total_days;
            if world
                .person(actor)
                .and_then(|p| p.cooldowns.get("trade_goods").copied())
                .is_some_and(|exp| today < exp)
            {
                // Refund the 10g entry cost since trade is on cooldown
                if let Some(a) = world.person_mut(actor) {
                    a.wealth = a.wealth.saturating_add(opt.gold_cost);
                }
                return CommandResult::err("You already completed a local trade deal this season.");
            }
            let margin = 2 + world.person(actor).map(|p| p.skills.trading as u32 / 15).unwrap_or(0);
            let paid_margin = crate::economy::transfer_person_person_gold(world, target, actor, margin);
            if let Some(a) = world.person_mut(actor) {
                a.wealth = a.wealth.saturating_add(opt.gold_cost); // return principal
                a.skills.trading = a.skills.trading.saturating_add(1).min(100);
                a.cooldowns.insert("trade_goods".to_string(), today.saturating_add(8));
            }
            CommandResult::ok(format!("Completed trade with {} (+{}g net profit).", tname, paid_margin))
        }
        InteractionKind::AskToApprentice => {
            if let Some(a) = world.person_mut(actor) {
                a.relations.insert(target, RelationshipKind::Mentor);
                a.skills.crafting = a.skills.crafting.saturating_add(4).min(100);
                if matches!(a.role, SocialRole::Commoner { .. }) {
                    a.role = SocialRole::Burgher {
                        craft: crate::types::CraftKind::Blacksmith,
                        rank: BurgherRank::Apprentice,
                    };
                }
            }
            CommandResult::ok(format!("Became an apprentice under {}.", tname))
        }
        InteractionKind::TakeAsApprentice => {
            if let Some(a) = world.person_mut(actor) {
                a.relations.insert(target, RelationshipKind::Apprentice);
            }
            CommandResult::ok(format!("Took {} on as your apprentice.", tname))
        }
        InteractionKind::BuyProperty => {
            // Property Ladder: Cottage (Tier 2 Dwelling) -> Workshop (Smithy/Kiln) -> Ship -> Noble Estate (Tier 4)!
            let home = world.person(actor).map(|p| p.home_town).unwrap_or(TownId(0));
            let owned_count = world
                .person(actor)
                .map(|p| p.owned_properties.len())
                .unwrap_or(0);
            let center = world.town(home).map(|t| t.center).unwrap_or((4, 4));
            let (bkind, btier, label, is_estate) = match owned_count {
                0 => (BuildingKind::Dwelling, 2, "Timber Cottage", false),
                1 => (BuildingKind::Kiln, 1, "Craft Workshop", false),
                2 => (BuildingKind::Dwelling, 3, "Merchant Townhouse", false),
                _ => (BuildingKind::Dwelling, 4, "Noble Estate", true),
            };
            let bid = BuildingId(world.buildings.len() as u32);
            let pid_prop = PropertyId(world.properties.len() as u32);
            world.buildings.push(Building {
                id: bid,
                town_id: home,
                kind: bkind,
                tier: btier,
                tile: center,
                condition: 100,
                property_id: Some(pid_prop),
                crop_growth: 0,
                crop_kind: CropKind::Wheat,
                soil_health: 100,
                abandoned_years: 0,
                great_work: None,
            });
            world.properties.push(Property {
                id: pid_prop,
                town_id: home,
                building_id: bid,
                kind: bkind,
                owner_id: Some(actor),
                tenants: Vec::new(),
                apprentices: Vec::new(),
                estimated_value: 45 + (owned_count as u32) * 35,
                rent_per_season: 6 + (owned_count as u32) * 4,
                is_noble_estate: is_estate,
            });
            if let Some(a) = world.person_mut(actor) {
                a.owned_properties.push(pid_prop);
                a.prestige += 15;
            }
            if let Some(tw) = world.town_mut(home) {
                tw.buildings.push(bid);
                tw.properties.push(pid_prop);
            }
            CommandResult::ok(format!("Acquired {} (Property #{}).", label, pid_prop.0))
        }
        InteractionKind::GiveArtifact => {
            if let Some(aid) = world.person(actor).and_then(|p| p.artifacts.first().copied()) {
                crate::mystic::transfer_artifact(world, aid, target, &format!("a gift from {}", aname));
                push_opinion(world, target, actor, "Gifted Relic", 35, None);
                CommandResult::ok(format!("Gifted artifact to {}.", tname))
            } else {
                CommandResult::err("No artifact to gift.")
            }
        }
        InteractionKind::SponsorDelve => {
            let site_id = world.mythic_sites.iter().find(|s| s.discovered).map(|s| s.id);
            if let Some(sid) = site_id {
                let site_tile = world.mythic_sites[sid.index()].tile;
                let home = world.person(actor).map(|p| p.home_town).unwrap_or(TownId(0));
                if crate::travel::start_field_mission(
                    world,
                    target,
                    FieldMissionKind::MythicDelve(sid),
                    home,
                    site_tile,
                    Some(actor),
                ) {
                    CommandResult::ok(format!("Sponsored {} to delve a Mythic Site.", tname))
                } else {
                    CommandResult::err("Target could not depart on delve.")
                }
            } else {
                CommandResult::err("No discovered Mythic Site.")
            }
        }
        InteractionKind::ProposeMarriage => {
            if let Some(a) = world.person_mut(actor) {
                a.spouse = Some(target);
            }
            if let Some(t) = world.person_mut(target) {
                t.spouse = Some(actor);
            }
            push_opinion(world, target, actor, "Married", 30, None);
            CommandResult::ok(format!("Married {}!", tname))
        }
        InteractionKind::ArrangeBetrothal => {
            let bid = world.alloc_betrothal_id();
            world.betrothals.push(Betrothal {
                id: bid,
                person_a: actor,
                person_b: target,
                arranged_year: world.clock.year,
                pact_id: None,
            });
            if let Some(a) = world.person_mut(actor) {
                a.betrothal = Some(bid);
            }
            if let Some(t) = world.person_mut(target) {
                t.betrothal = Some(bid);
            }
            CommandResult::ok(format!("Arranged betrothal with {}.", tname))
        }
        InteractionKind::BreakBetrothal => {
            if let Some(a) = world.person_mut(actor) {
                a.betrothal = None;
            }
            if let Some(t) = world.person_mut(target) {
                t.betrothal = None;
            }
            push_opinion(world, target, actor, "Broke Betrothal", -30, expires);
            CommandResult::ok(format!("Broke betrothal with {}.", tname))
        }
        InteractionKind::AssignWard => {
            if let Some(t) = world.person_mut(target) {
                t.guardian = Some(actor);
            }
            if let Some(a) = world.person_mut(actor) {
                if !a.wards.contains(&target) {
                    a.wards.push(target);
                }
            }
            CommandResult::ok(format!("Took {} as your ward.", tname))
        }
        InteractionKind::LegitimizeBastard => {
            if let Some(t) = world.person_mut(target) {
                t.is_bastard = false;
            }
            CommandResult::ok(format!("Legitimized {} into your dynasty.", tname))
        }
        InteractionKind::DemandConversion => {
            let my_faith = world.person(actor).and_then(|p| p.faith_id);
            if let Some(t) = world.person_mut(target) {
                t.faith_id = my_faith;
            }
            CommandResult::ok(format!("{} converted to your faith.", tname))
        }
        InteractionKind::PrySecret => {
            let existing = world
                .secrets
                .iter_mut()
                .find(|s| !s.exposed && s.owner_id == target);
            if let Some(s) = existing {
                s.known_by.insert(actor);
                CommandResult::ok(format!("Uncovered secret on {}: {}", tname, s.summary))
            } else if world.rng.chance_pct(45) {
                let sid = SecretId(world.secrets.len() as u32);
                let mut known_by = BTreeSet::new();
                known_by.insert(actor);
                world.secrets.push(Secret {
                    id: sid,
                    kind: SecretKind::Embezzler,
                    owner_id: target,
                    related_person: None,
                    summary: format!("{} quietly skimmed guild coin.", tname),
                    known_by,
                    exposed: false,
                    created_year: world.clock.year,
                });
                CommandResult::ok(format!("Uncovered a secret held by {}!", tname))
            } else {
                CommandResult::ok(format!("Found no actionable secrets on {}.", tname))
            }
        }
        InteractionKind::ExposeSecret => {
            if let Some(sec_id) = world
                .secrets
                .iter()
                .find(|s| !s.exposed && s.owner_id == target && s.known_by.contains(&actor))
                .map(|s| s.id)
            {
                match crate::intrigue::expose_secret(world, actor, sec_id) {
                    Ok(()) => CommandResult::ok(format!("Publicly exposed {}'s secret!", tname)),
                    Err(e) => CommandResult::err(e),
                }
            } else {
                CommandResult::err("No unexposed secret known.")
            }
        }
        InteractionKind::BlackmailForHook => {
            if let Some(sec_id) = world
                .secrets
                .iter()
                .find(|s| !s.exposed && s.owner_id == target && s.known_by.contains(&actor))
                .map(|s| s.id)
            {
                match crate::intrigue::blackmail_for_hook(world, actor, sec_id) {
                    Ok(_) => CommandResult::ok(format!("Gained a Hook on {} through blackmail!", tname)),
                    Err(e) => CommandResult::err(e),
                }
            } else {
                CommandResult::err("No unexposed secret known to blackmail.")
            }
        }
        InteractionKind::StartMurderScheme
        | InteractionKind::StartAbductScheme
        | InteractionKind::StartFabricateClaim
        | InteractionKind::StartPalaceCoup
        | InteractionKind::StartStealArtifact => {
            let skind = match kind {
                InteractionKind::StartMurderScheme => SchemeKind::Murder,
                InteractionKind::StartAbductScheme => SchemeKind::Abduct,
                InteractionKind::StartFabricateClaim => SchemeKind::FabricateClaim,
                InteractionKind::StartPalaceCoup => SchemeKind::PalaceCoup,
                _ => SchemeKind::StealArtifact,
            };
            match crate::intrigue::start_scheme(world, actor, target, skind) {
                Ok(_) => CommandResult::ok(format!("Started {} against {}.", skind.label(), tname)),
                Err(e) => CommandResult::err(e),
            }
        }
        InteractionKind::RecruitSchemeAgent => {
            if let Some(s) = world
                .schemes
                .iter_mut()
                .find(|s| s.active && s.owner_id == actor && s.target_id != target)
            {
                if !s.agents.insert(target) {
                    if let Some(a) = world.person_mut(actor) {
                        a.wealth = a.wealth.saturating_add(opt.gold_cost);
                    }
                    return CommandResult::err(format!("{} is already a co-conspirator in your scheme.", tname));
                }
                s.success_chance = s.success_chance.saturating_add(12).min(95);
                CommandResult::ok(format!("Recruited {} into your scheme (+12% success).", tname))
            } else {
                CommandResult::err("No active scheme to recruit into.")
            }
        }
        InteractionKind::AppointCouncil => {
            let Some(pt) = crate::titles::primary_title(world, actor) else {
                return CommandResult::err("You hold no realm title.");
            };
            if let Some(title) = world.title_mut(pt) {
                let open_seat = CouncilSeat::ALL
                    .iter()
                    .copied()
                    .find(|&s| title.council.get(s).is_none())
                    .unwrap_or(CouncilSeat::Chancellor);
                title.council.set(open_seat, Some(target));
                push_opinion(world, target, actor, "Appointed Councillor", 20, expires);
                CommandResult::ok(format!("Appointed {} as {}.", tname, open_seat.label()))
            } else {
                CommandResult::err("Title not found.")
            }
        }
        InteractionKind::DismissCouncil => {
            if let Some(pt) = crate::titles::primary_title(world, actor) {
                if let Some(title) = world.title_mut(pt) {
                    title.council.remove_person(target);
                }
            }
            push_opinion(world, target, actor, "Dismissed from Council", -25, expires);
            CommandResult::ok(format!("Dismissed {} from the council.", tname))
        }
        InteractionKind::GrantTitle => {
            let grantable = world
                .titles
                .iter()
                .find(|ti| {
                    ti.dissolved_year.is_none()
                        && ti.holder == Some(actor)
                        && Some(ti.id) != crate::titles::primary_title(world, actor)
                })
                .map(|ti| ti.id);
            let Some(tid) = grantable else {
                return CommandResult::err("You have no spare secondary title to grant.");
            };
            match crate::titles::grant_title(world, tid, target) {
                Ok(()) => {
                    push_opinion(world, target, actor, "Granted Landed Title", 40, None);
                    CommandResult::ok(format!("Granted title to {}.", tname))
                }
                Err(e) => CommandResult::err(e),
            }
        }
        InteractionKind::RevokeTitle => {
            let Some(tgt_title) = crate::titles::primary_title(world, target) else {
                return CommandResult::err("Target holds no title.");
            };
            let is_traitor = world
                .person(target)
                .is_some_and(|p| p.traitor_revocation_cause);
            match crate::titles::revoke_title(world, tgt_title, actor) {
                Ok(()) => {
                    if let Some(t) = world.person_mut(target) {
                        t.traitor_revocation_cause = false;
                    }
                    CommandResult::ok(if is_traitor {
                        format!("Revoked title from traitor {} with 0 tyranny!", tname)
                    } else {
                        format!("Revoked title from {}.", tname)
                    })
                }
                Err(e) => CommandResult::err(e),
            }
        }
        InteractionKind::ModifyFeudalContract => {
            if let Some(tgt_title) = crate::titles::primary_title(world, target) {
                if let Some(ti) = world.title_mut(tgt_title) {
                    let c = ti.vassal_contract.get_or_insert_with(FeudalContract::default);
                    c.tax = ObligationLevel::High;
                }
                CommandResult::ok(format!("Modified {}'s feudal contract.", tname))
            } else {
                CommandResult::err("Target is not a landed vassal.")
            }
        }
        InteractionKind::Imprison => {
            let my_realm = crate::titles::primary_title(world, actor).unwrap_or(TitleId(0));
            let my_town = world.person(actor).map(|p| p.home_town).unwrap_or(TownId(0));
            let today = world.clock.total_days;
            let captor_tile = crate::travel::safe_town_tile(world, my_town);
            if let Some(t) = world.person_mut(target) {
                t.tile = captor_tile;
                t.activity = ActivityMode::Imprisoned {
                    captor_town: my_town,
                    captor_realm: my_realm,
                    since_day: today,
                    ransom_gold: 100,
                };
            }
            let held: Vec<TitleId> = world
                .titles
                .iter()
                .filter(|ti| ti.dissolved_year.is_none() && ti.holder == Some(target))
                .map(|ti| ti.id)
                .collect();
            for fac in &mut world.factions {
                if !fac.active {
                    continue;
                }
                for &ht in &held {
                    fac.member_titles.remove(&ht);
                }
                if fac.leader_id == target {
                    fac.active = false;
                }
            }
            CommandResult::ok(format!("Imprisoned {} in the dungeon.", tname))
        }
        InteractionKind::Execute => {
            crate::people::on_person_died(world, target, DeathCause::Execution);
            if crate::mystic::person_has_artifact(world, actor, crate::types::ArtifactKind::DiademOfConcord) {
                if let Some(a) = world.person_mut(actor) {
                    a.stress = a.stress.saturating_add(15).min(100);
                }
            }
            CommandResult::ok(format!("Executed {}.", tname))
        }
        InteractionKind::BanishExile => {
            let from_town = world.person(target).map(|p| p.home_town).unwrap_or(TownId(0));
            crate::travel::banish_person(world, target, from_town);
            CommandResult::ok(format!("Banished {} beyond the town walls.", tname))
        }
        InteractionKind::Pardon => {
            let home_center = world
                .person(target)
                .map(|p| crate::travel::safe_town_tile(world, p.home_town))
                .unwrap_or_else(|| crate::travel::find_nearest_walkable_land(world, (world.width / 2, world.height / 2)));
            if let Some(t) = world.person_mut(target) {
                t.traitor_revocation_cause = false;
                t.tile = home_center;
                t.activity = ActivityMode::InTown {
                    task: TownTask::Idle,
                };
            }
            push_opinion(world, target, actor, "Royal Pardon", 30, expires);
            CommandResult::ok(format!("Pardoned and released {}.", tname))
        }
        InteractionKind::EnnobleOrKnight => {
            if let Some(t) = world.person_mut(target) {
                t.is_knight = true;
                t.prestige += 25;
            }
            let house = world.person(target).map(|p| p.house_id).unwrap_or(crate::id::HouseId(0));
            crate::people::promote_to_ruler_or_noble(world, target, SocialRole::LandedNoble { house });
            push_opinion(world, target, actor, "Dubbed Knight", 35, None);
            CommandResult::ok(format!("Ennobled and knighted {}!", tname))
        }
    }
}

fn push_opinion(
    world: &mut SimWorld,
    from: PersonId,
    to: PersonId,
    label: &str,
    value: i16,
    expires_year: Option<u32>,
) {
    if let Some(p) = world.person_mut(from) {
        p.opinion_modifiers
            .entry(to)
            .or_default()
            .push(OpinionModifier {
                label: label.to_string(),
                value,
                expires_year,
            });
    }
}

fn set_mutual_relation(world: &mut SimWorld, a: PersonId, b: PersonId, rel: RelationshipKind) {
    if let Some(pa) = world.person_mut(a) {
        pa.relations.insert(b, rel);
    }
    if let Some(pb) = world.person_mut(b) {
        pb.relations.insert(a, rel);
    }
}

fn handle_resolve_dilemma(world: &mut SimWorld, dilemma_id: u32, choice_id: &str) -> CommandResult {
    let Some(card) = world.pending_dilemma.clone() else {
        return CommandResult::err("No active dilemma card.");
    };
    if card.id != dilemma_id {
        return CommandResult::err("Dilemma ID mismatch.");
    }
    let Some(choice) = card.choices.iter().find(|c| c.id == choice_id).cloned() else {
        return CommandResult::err("Unknown dilemma choice.");
    };
    world.pending_dilemma = None;

    let home_town = world.person(card.person_id).map(|p| p.home_town);
    if let Some(p) = world.person_mut(card.person_id) {
        if choice.stress_delta > 0 {
            p.stress = p.stress.saturating_add(choice.stress_delta as u8).min(100);
        } else {
            p.stress = p.stress.saturating_sub((-choice.stress_delta) as u8);
        }
    }
    if choice.gold_delta > 0 {
        let amt = choice.gold_delta as u32;
        if let Some(p) = world.person_mut(card.person_id) {
            p.wealth = p.wealth.saturating_add(amt);
        }
        world.economy_ledger.total_minted_gold = world
            .economy_ledger
            .total_minted_gold
            .saturating_add(amt as u64);
    } else if choice.gold_delta < 0 {
        let amt = (-choice.gold_delta) as u32;
        if let Some(ht) = home_town {
            let _ = crate::economy::transfer_person_town_gold(world, card.person_id, ht, amt, true);
        } else if let Some(p) = world.person_mut(card.person_id) {
            let spent = amt.min(p.wealth);
            p.wealth -= spent;
            world.economy_ledger.total_destroyed_gold = world
                .economy_ledger
                .total_destroyed_gold
                .saturating_add(spent as u64);
        }
    }

    // Execute dilemma effect key!
    if let Some(site_str) = choice.effect_key.strip_prefix("delve_bold:") {
        if let Ok(raw) = site_str.parse::<u32>() {
            if let Some((sk, st)) = world
                .mythic_sites
                .get(raw as usize)
                .map(|s| (s.kind, s.tile))
            {
                let delver = card.other_person.unwrap_or(card.person_id);
                let sponsor = if card.other_person.is_some() {
                    Some(card.person_id)
                } else {
                    None
                };
                crate::mystic::resolve_site_delve_outcome(
                    world,
                    delver,
                    crate::id::SiteId(raw),
                    sponsor,
                    sk,
                    st,
                    true,
                );
            }
        }
    } else if let Some(site_str) = choice.effect_key.strip_prefix("delve_lore:") {
        if let Ok(raw) = site_str.parse::<u32>() {
            if let Some((sk, st)) = world
                .mythic_sites
                .get(raw as usize)
                .map(|s| (s.kind, s.tile))
            {
                let delver = card.other_person.unwrap_or(card.person_id);
                let sponsor = if card.other_person.is_some() {
                    Some(card.person_id)
                } else {
                    None
                };
                crate::mystic::resolve_site_delve_outcome(
                    world,
                    delver,
                    crate::id::SiteId(raw),
                    sponsor,
                    sk,
                    st,
                    false,
                );
            }
        }
    } else if let Some(cope) = choice.effect_key.strip_prefix("coping:") {
        let ct = match cope {
            "drunkard" => CopingTrait::Drunkard,
            "reclusive" => CopingTrait::Reclusive,
            "flagellant" => CopingTrait::Flagellant,
            _ => CopingTrait::Confidant,
        };
        if let Some(p) = world.person_mut(card.person_id) {
            if p.coping_traits.len() < 2 && !p.coping_traits.contains(&ct) {
                p.coping_traits.push(ct);
            }
            // Note: choice.stress_delta (-45) was already applied above!
        }
    }

    if let Some(p_str) = choice.effect_key.strip_prefix("role_prestige:") {
        if let Ok(pts) = p_str.parse::<i32>() {
            if let Some(p) = world.person_mut(card.person_id) {
                p.prestige += pts;
            }
            if let Some(ht) = home_town {
                if let Some(t) = world.town_mut(ht) {
                    t.unrest = t.unrest.saturating_sub(6);
                }
            }
        }
    } else if let Some(f_str) = choice.effect_key.strip_prefix("role_favour:") {
        if let Ok(fav) = f_str.parse::<u32>() {
            world.divine_favour = world.divine_favour.saturating_add(fav).min(500);
            if let Some(p) = world.person_mut(card.person_id) {
                p.prestige += 20;
            }
            if let Some(ht) = home_town {
                if let Some(t) = world.town_mut(ht) {
                    t.unrest = t.unrest.saturating_sub(8);
                }
            }
        }
    } else if let Some(rest) = choice.effect_key.strip_prefix("role_skill:") {
        let mut parts = rest.split(':');
        if let (Some(sk), Some(amt_s)) = (parts.next(), parts.next()) {
            if let Ok(amt) = amt_s.parse::<u8>() {
                if let Some(p) = world.person_mut(card.person_id) {
                    match sk {
                        "trading" => p.skills.trading = p.skills.trading.saturating_add(amt).min(100),
                        "combat" => p.skills.combat = p.skills.combat.saturating_add(amt).min(100),
                        "leadership" => {
                            p.skills.leadership = p.skills.leadership.saturating_add(amt).min(100);
                            p.prestige += 20;
                        }
                        "intrigue" => p.skills.intrigue = p.skills.intrigue.saturating_add(amt).min(100),
                        "scholarship" => {
                            p.skills.scholarship = p.skills.scholarship.saturating_add(amt).min(100);
                            p.prestige += 15;
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    CommandResult::ok(format!("Resolved dilemma: {}.", choice.label))
}

fn handle_create_duchy(
    world: &mut SimWorld,
    towns: Vec<TownId>,
    recipient: PersonId,
) -> CommandResult {
    let Some(pid) = require_adult_inhabited(world) else {
        return CommandResult::err("Too young (under 16) or not inhabiting a ruler.");
    };
    let Some(my_title) = crate::titles::primary_title(world, pid) else {
        return CommandResult::err("Only a sitting ruler can create a Duchy.");
    };
    let my_top = crate::titles::top_liege(world, my_title);
    if towns.len() < 2
        || !towns
            .iter()
            .all(|&tid| crate::titles::town_top_realm(world, tid) == Some(my_top))
    {
        return CommandResult::err("A Duchy requires at least 2 living towns inside your realm.");
    }
    let my_tier = world.title(my_title).map(|t| t.tier).unwrap_or(TitleTier::Barony);
    let capital = towns[0];
    let duchy_name = format!(
        "Duchy of {}",
        world
            .town(capital)
            .map(|t| t.name.as_str())
            .unwrap_or("the March")
    );
    let duchy_id = TitleId(world.titles.len() as u32);
    let liege_opt = if my_tier > TitleTier::Duchy {
        Some(my_title)
    } else {
        None
    };

    world.titles.push(Title {
        id: duchy_id,
        tier: TitleTier::Duchy,
        name: duchy_name.clone(),
        color_idx: world.title(my_title).map(|t| t.color_idx).unwrap_or(3),
        holder: Some(recipient),
        de_facto_liege: liege_opt,
        de_jure_liege: liege_opt,
        town_id: None,
        capital_town: Some(capital),
        government: GovernmentForm::FeudalMonarchy,
        succession_law: SuccessionLaw::Primogeniture,
        crown_authority: AuthorityLevel::Low,
        tax_law: ObligationLevel::Normal,
        levy_law: ObligationLevel::Normal,
        religious_policy_zealous: false,
        vassal_contract: liege_opt.map(|_| FeudalContract::default()),
        de_jure_drift: None,
        tenure_years_under_liege: 0,
        crushed_rebellion_until_year: None,
        fealty_sworn_year: Some(world.clock.year),
        golden_age_years: 0,
        de_jure_cemented: false,
        legitimacy: 70,
        administrative_decadence: 0,
        regent: None,
        council: Default::default(),
        war_directive: WarDirective::Auto,
        created_year: world.clock.year,
        dissolved_year: None,
        founder_name: world.full_name(pid),
        peak_towns: towns.len() as u16,
        peak_tier: TitleTier::Duchy,
        fall_cause: None,
    });

    for tid in towns {
        if let Some(barony) = world.town(tid).map(|t| t.barony_title) {
            let _ = crate::titles::set_liege(world, barony, Some(duchy_id));
            if let Some(b) = world.title_mut(barony) {
                b.de_jure_liege = Some(duchy_id);
            }
        }
    }
    let _ = crate::titles::grant_title(world, duchy_id, recipient);
    world.counters.de_jure_duchies_created =
        world.counters.de_jure_duchies_created.saturating_add(1);
    crate::titles::reconcile_all_titles(world);
    CommandResult::ok(format!("Created and granted {}.", duchy_name))
}

fn handle_create_vassal_kingdom(
    world: &mut SimWorld,
    duchies: Vec<TitleId>,
    recipient: PersonId,
) -> CommandResult {
    let Some(pid) = require_adult_inhabited(world) else {
        return CommandResult::err("Too young (under 16) or not inhabiting a ruler.");
    };
    let Some(my_title) = crate::titles::primary_title(world, pid) else {
        return CommandResult::err("Only an Emperor can create a Vassal Kingdom.");
    };
    if world.title(my_title).map(|t| t.tier) != Some(TitleTier::Empire) {
        return CommandResult::err("Only an Emperor can create a Vassal Kingdom.");
    }
    if duchies.len() < 2
        || !duchies.iter().all(|&did| {
            did != my_title
                && world.title(did).is_some_and(|d| {
                    d.dissolved_year.is_none()
                        && d.tier == TitleTier::Duchy
                        && crate::titles::top_liege(world, did) == my_title
                })
        })
    {
        return CommandResult::err("A Vassal Kingdom requires at least 2 Duchies under your Empire.");
    }
    let cap = world.title(duchies[0]).and_then(|d| d.capital_town);
    let kname = format!(
        "Kingdom of {}",
        cap.and_then(|tid| world.town(tid))
            .map(|t| t.name.as_str())
            .unwrap_or("the Realm")
    );
    let kid = TitleId(world.titles.len() as u32);
    world.titles.push(Title {
        id: kid,
        tier: TitleTier::Kingdom,
        name: kname.clone(),
        color_idx: world.title(my_title).map(|t| t.color_idx).unwrap_or(5),
        holder: Some(recipient),
        de_facto_liege: Some(my_title),
        de_jure_liege: Some(my_title),
        town_id: None,
        capital_town: cap,
        government: GovernmentForm::FeudalMonarchy,
        succession_law: SuccessionLaw::Primogeniture,
        crown_authority: AuthorityLevel::Low,
        tax_law: ObligationLevel::Normal,
        levy_law: ObligationLevel::Normal,
        religious_policy_zealous: false,
        vassal_contract: Some(FeudalContract::default()),
        de_jure_drift: None,
        tenure_years_under_liege: 0,
        crushed_rebellion_until_year: None,
        fealty_sworn_year: Some(world.clock.year),
        golden_age_years: 0,
        de_jure_cemented: false,
        legitimacy: 75,
        administrative_decadence: 0,
        regent: None,
        council: Default::default(),
        war_directive: WarDirective::Auto,
        created_year: world.clock.year,
        dissolved_year: None,
        founder_name: world.full_name(pid),
        peak_towns: (duchies.len() * 2) as u16,
        peak_tier: TitleTier::Kingdom,
        fall_cause: None,
    });
    for did in duchies {
        let _ = crate::titles::set_liege(world, did, Some(kid));
    }
    let _ = crate::titles::grant_title(world, kid, recipient);
    world.counters.de_jure_vassal_kingdoms_created =
        world.counters.de_jure_vassal_kingdoms_created.saturating_add(1);
    crate::titles::reconcile_all_titles(world);
    CommandResult::ok(format!("Created and granted Vassal {}.", kname))
}

fn handle_form_hybrid_culture(world: &mut SimWorld, target_culture: CultureId) -> CommandResult {
    let Some(pid) = require_adult_inhabited(world) else {
        return CommandResult::err("Too young (under 16) or not inhabiting a character.");
    };
    let Some((my_cul, home_town)) = world.person(pid).map(|p| (p.culture_id, p.home_town)) else {
        return CommandResult::err("Unknown character.");
    };
    if my_cul == target_culture {
        return CommandResult::err("Cannot hybridize a culture with itself.");
    }
    let (Some(ca), Some(cb)) = (
        world.culture(my_cul).cloned(),
        world.culture(target_culture).cloned(),
    ) else {
        return CommandResult::err("Unknown target culture.");
    };
    let acc = ca.acceptance.get(&target_culture).copied().unwrap_or(0);
    if acc < CULTURE_HYBRID_MIN_ACCEPTANCE {
        return CommandResult::err(format!(
            "Cultural acceptance must be at least {}% (currently {}%).",
            CULTURE_HYBRID_MIN_ACCEPTANCE, acc
        ));
    }

    // STRICT: pick 2 distinct non-repeating traditions (`duplicate_hybrid_traditions == 0`)!
    let mut trads: Vec<CulturalTradition> = Vec::new();
    for &t in ca.traditions.iter().chain(cb.traditions.iter()) {
        if !trads.contains(&t) {
            trads.push(t);
        }
        if trads.len() == 2 {
            break;
        }
    }
    for t in [
        CulturalTradition::FeudalLevies,
        CulturalTradition::CharteredGuilds,
        CulturalTradition::ScholarlyChronicles,
    ] {
        if trads.len() < 2 && !trads.contains(&t) {
            trads.push(t);
        }
    }

    let new_id = CultureId(world.cultures.len() as u32);
    let prefix_a: String = ca.name.chars().take(4).collect();
    let suffix_b: String = cb.name.chars().take(5).collect();
    let hybrid_name = format!("{}-{}", prefix_a, suffix_b);

    let mut acceptance = BTreeMap::new();
    acceptance.insert(my_cul, 80);
    acceptance.insert(target_culture, 80);

    world.cultures.push(Culture {
        id: new_id,
        name: hybrid_name.clone(),
        color_idx: (ca.color_idx + 5) % 24,
        homeland_town: home_town,
        parent_cultures: vec![my_cul, target_culture],
        traditions: trads,
        way_of_life: WayOfLife::FrontierFolk,
        acceptance,
        created_year: world.clock.year,
    });
    if let Some(p) = world.person_mut(pid) {
        p.culture_id = new_id;
    }
    if let Some(t) = world.town_mut(home_town) {
        t.culture_id = new_id;
    }
    CommandResult::ok(format!("Formed the {} hybrid culture!", hybrid_name))
}

fn check_life_path_progress(world: &mut SimWorld, pid: PersonId) {
    let Some(lp) = world.person(pid).and_then(|p| p.life_path.clone()) else {
        return;
    };
    if lp.completed || lp.step > LIFE_PATH_TOTAL_STEPS {
        return;
    }

    let met = match (lp.kind, lp.step) {
        (LifePathKind::CraftAndMerchant, 1) => world.person(pid).is_some_and(|p| {
            matches!(p.role, SocialRole::Burgher { .. }) || p.skills.crafting >= 35
        }),
        (LifePathKind::CraftAndMerchant, 2) => {
            world.person(pid).is_some_and(|p| !p.owned_properties.is_empty())
        }
        (LifePathKind::CraftAndMerchant, 3) => {
            world.person(pid).is_some_and(|p| p.wealth >= 120 || p.skills.trading >= 50)
        }
        (LifePathKind::CraftAndMerchant, 4) => world
            .guilds
            .iter()
            .any(|g| g.guildmaster == Some(pid))
            || world.person(pid).is_some_and(|p| p.wealth >= 250),
        (LifePathKind::CraftAndMerchant, _) => {
            crate::titles::is_sitting_ruler(world, pid)
                || world.person(pid).is_some_and(|p| p.owned_properties.len() >= 3)
        }
        (LifePathKind::SwordAndAdventurer, 1) => world.person(pid).is_some_and(|p| {
            p.skills.combat >= 35 || matches!(p.role, SocialRole::Outcast { kind: OutcastKind::Mercenary | OutcastKind::Adventurer })
        }),
        (LifePathKind::SwordAndAdventurer, 2) => {
            world.person(pid).is_some_and(|p| p.prestige >= 40 && p.skills.combat >= 45)
        }
        (LifePathKind::SwordAndAdventurer, 3) => {
            world.camps.iter().any(|c| c.active && c.leader_id == pid)
                || world.person(pid).is_some_and(|p| p.skills.leadership >= 50)
        }
        (LifePathKind::SwordAndAdventurer, 4) => {
            world.person(pid).is_some_and(|p| p.is_knight || p.skills.combat >= 65)
        }
        (LifePathKind::SwordAndAdventurer, _) => crate::titles::is_sitting_ruler(world, pid),
        (LifePathKind::Shadow, 1) => world.secrets.iter().any(|s| s.known_by.contains(&pid)),
        (LifePathKind::Shadow, 2) => world.hooks.iter().any(|h| h.holder_id == pid),
        (LifePathKind::Shadow, 3) => {
            world.schemes.iter().any(|s| s.owner_id == pid && !s.agents.is_empty())
        }
        (LifePathKind::Shadow, 4) => world.hooks.iter().any(|h| {
            h.holder_id == pid && crate::titles::is_sitting_ruler(world, h.target_id)
        }),
        (LifePathKind::Shadow, _) => world
            .schemes
            .iter()
            .any(|s| s.owner_id == pid && s.kind == SchemeKind::PalaceCoup),
        (LifePathKind::Faith, 1) => {
            world.person(pid).is_some_and(|p| p.faith_id.is_some())
        }
        (LifePathKind::Faith, 2) => world
            .person(pid)
            .is_some_and(|p| p.blessed_until_year.is_some() || !p.plague_immune.is_empty()),
        (LifePathKind::Faith, 3) => world
            .orders
            .iter()
            .any(|o| o.members.contains(&pid))
            || world.person(pid).is_some_and(|p| matches!(p.role, SocialRole::Clergy { .. })),
        (LifePathKind::Faith, 4) => world.person(pid).is_some_and(|p| p.prestige >= 80),
        (LifePathKind::Faith, _) => world
            .faiths
            .iter()
            .any(|f| f.head_of_faith == Some(pid))
            || crate::titles::is_sitting_ruler(world, pid),
    };

    if met {
        if let Some(p) = world.person_mut(pid) {
            if let Some(ref mut progress) = p.life_path {
                p.prestige += 20;
                if progress.step >= LIFE_PATH_TOTAL_STEPS {
                    progress.completed = true;
                    p.prestige += 60;
                } else {
                    progress.step += 1;
                }
            }
        }
    }
}

fn fire_mental_break_dilemma(world: &mut SimWorld, pid: PersonId) {
    world.counters.next_dilemma_id = world.counters.next_dilemma_id.saturating_add(1);
    world.pending_dilemma = Some(DilemmaCard {
        id: world.counters.next_dilemma_id,
        title: "Mental Break — The Weight of the World".to_string(),
        body: "Months of relentless strain have pushed you to the brink. Choose how you will cope with this crushing stress.".to_string(),
        person_id: pid,
        other_person: None,
        site_id: None,
        scheme_id: None,
        choices: vec![
            DilemmaChoice {
                id: "confidant".to_string(),
                label: "Confide in a trusted soul".to_string(),
                description: "Gain the Confidant coping trait and release 45 Stress.".to_string(),
                trait_tag: Some(Trait::Gregarious),
                stress_delta: -45,
                stress_trait_label: None,
                gold_delta: 0,
                effect_key: "coping:confidant".to_string(),
            },
            DilemmaChoice {
                id: "reclusive".to_string(),
                label: "Bar the chamber doors in solitude".to_string(),
                description: "Gain the Reclusive coping trait and release 45 Stress.".to_string(),
                trait_tag: Some(Trait::Shy),
                stress_delta: -45,
                stress_trait_label: None,
                gold_delta: 0,
                effect_key: "coping:reclusive".to_string(),
            },
            DilemmaChoice {
                id: "drunkard".to_string(),
                label: "Drown sorrow at the tavern hearth".to_string(),
                description: "Gain the Drunkard coping trait, spend 10g, and release 45 Stress.".to_string(),
                trait_tag: None,
                stress_delta: -45,
                stress_trait_label: None,
                gold_delta: -10,
                effect_key: "coping:drunkard".to_string(),
            },
        ],
    });
}

fn build_succession_handoff(world: &SimWorld, deceased_id: PersonId) -> SuccessionHandoff {
    let (age, cause, house_id, children, existing_ep) = match world.person(deceased_id) {
        Some(p) => {
            let dc = match p.activity {
                ActivityMode::Dead { cause, .. } => cause,
                _ => DeathCause::OldAge,
            };
            (p.age, dc, p.house_id, p.children.clone(), p.epitaph.clone())
        }
        None => (0, DeathCause::OldAge, crate::id::HouseId(0), Vec::new(), None),
    };

    let epitaph = existing_ep
        .unwrap_or_else(|| crate::chronicle::generate_epitaph(world, deceased_id, cause));

    let mut candidates: Vec<HeirCandidate> = Vec::new();
    for cid in children {
        if let Some(c) = world.person(cid) {
            if c.alive {
                candidates.push(HeirCandidate {
                    person_id: cid,
                    name: world.full_name(cid),
                    relation: "Child".to_string(),
                    age: c.age,
                });
            }
        }
    }
    for p in &world.people {
        if p.alive
            && p.id != deceased_id
            && p.house_id == house_id
            && !candidates.iter().any(|c| c.person_id == p.id)
        {
            candidates.push(HeirCandidate {
                person_id: p.id,
                name: world.full_name(p.id),
                relation: "Dynasty Kin".to_string(),
                age: p.age,
            });
            if candidates.len() >= 6 {
                break;
            }
        }
    }

    let primary_heir = candidates.first().map(|c| c.person_id);
    SuccessionHandoff {
        deceased_id,
        deceased_name: world.full_name(deceased_id),
        epitaph,
        years_lived: age,
        cause,
        primary_heir,
        candidates,
    }
}

fn find_frontier_site_same_landmass(world: &SimWorld, origin_town: TownId) -> Option<(u16, u16)> {
    let (center, lm) = world.town(origin_town).map(|t| (t.center, t.landmass_id))?;
    for r in (MIN_TOWN_SPACING as i32 + 2)..=(MIN_TOWN_SPACING as i32 + 28) {
        for (dx, dy) in [(r, 0), (-r, 0), (0, r), (0, -r), (r, r), (-r, -r), (r, -r), (-r, r)] {
            let nx = center.0 as i32 + dx;
            let ny = center.1 as i32 + dy;
            if !world.in_bounds(nx, ny) {
                continue;
            }
            let ux = nx as u16;
            let uy = ny as u16;
            if !world.tile(ux, uy).terrain.is_habitable()
                || !crate::topology::is_passable_on_foot(world, ux, uy)
            {
                continue;
            }
            let tile_lm = world
                .topology
                .landmass_id
                .get(world.tile_idx(ux, uy))
                .copied()
                .unwrap_or(0);
            if lm != 0 && tile_lm != 0 && tile_lm != lm {
                continue;
            }
            let far = world.towns.iter().all(|t| {
                !t.alive || crate::travel::chebyshev_dist(t.center, (ux, uy)) >= MIN_TOWN_SPACING
            });
            if far {
                return Some((ux, uy));
            }
        }
    }
    None
}
