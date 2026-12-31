//! Canonical Single-Source-of-Truth Feudal `TitleGraph`, De Jure Drift, Succession,
//! Vassal Contracts, Regency, Traitor Title Revocation, and Personal Unions.
//! Owned in Wave 2B by `sim-politics`.

use crate::id::{PersonId, TitleId, TownId};
use crate::types::{
    text, ActivityMode, AuthorityLevel, ChronicleCategory, CouncilSeats, DeJureDrift,
    FeudalContract, GovernmentForm, ObligationLevel, RegencyState, RelationshipKind, SiteKind,
    SocialRole, SpecialRight, SuccessionLaw, TechId, Title, TitleClaim, TitleTier, Trait,
    VisualScene, VisualSceneKind, WarDirective, DE_JURE_DRIFT_YEARS, EMPIRE_CEMENT_MIN_TOWNS,
    EMPIRE_CEMENT_YEARS,
};
use crate::world::SimWorld;
use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// Pure Query Functions (Derived Live From TitleGraph — Never Cached Strings!)
// ============================================================================

/// Returns `true` if `person_id` is currently acting as Regent for any active title.
pub fn is_active_regent(world: &SimWorld, person_id: PersonId) -> bool {
    world.titles.iter().any(|t| {
        t.dissolved_year.is_none()
            && t.regent
                .as_ref()
                .is_some_and(|r| r.regent_id == person_id)
    })
}

/// Returns the title `person_id` currently governs as Regent, if any.
pub fn regency_title(world: &SimWorld, person_id: PersonId) -> Option<TitleId> {
    world
        .titles
        .iter()
        .find(|t| {
            t.dissolved_year.is_none()
                && t.regent
                    .as_ref()
                    .is_some_and(|r| r.regent_id == person_id)
        })
        .map(|t| t.id)
}

/// Returns `true` if `person_id` is the Head of Faith for any living faith.
pub fn is_head_of_faith(world: &SimWorld, person_id: PersonId) -> bool {
    world
        .faiths
        .iter()
        .any(|f| f.head_of_faith == Some(person_id))
}

/// Returns `true` if `person_id` holds any active (non-dissolved) title, is an active Regent,
/// or is a Head of Faith — guaranteeing ALL sitting rulers (including Republic Archons, Mayors,
/// and High Priests) receive the Ruler Role Bar.
pub fn is_sitting_ruler(world: &SimWorld, person_id: PersonId) -> bool {
    world
        .titles
        .iter()
        .any(|t| t.dissolved_year.is_none() && t.holder == Some(person_id))
        || is_active_regent(world, person_id)
        || is_head_of_faith(world, person_id)
}

/// Returns the highest-tier active title held by `person_id`, if any.
pub fn primary_title(world: &SimWorld, person_id: PersonId) -> Option<TitleId> {
    world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none() && t.holder == Some(person_id))
        .max_by_key(|t| (t.tier, std::cmp::Reverse(t.id.0)))
        .map(|t| t.id)
}

/// Walks `de_facto_liege` safely (with cycle & dissolved-parent guard) to return
/// the independent top-level realm title.
pub fn top_liege(world: &SimWorld, start: TitleId) -> TitleId {
    let mut current = start;
    let mut visited = [TitleId(u32::MAX); 8];
    for i in 0..8 {
        visited[i] = current;
        let Some(t) = world.title(current) else {
            break;
        };
        let Some(parent) = t.de_facto_liege else {
            break;
        };
        if parent == current || visited[..=i].contains(&parent) {
            break;
        }
        let Some(pt) = world.title(parent) else {
            break;
        };
        if pt.dissolved_year.is_some() || pt.tier <= t.tier {
            break;
        }
        current = parent;
    }
    current
}

/// Returns the independent top-level realm governing `town_id`, if the town is alive.
pub fn town_top_realm(world: &SimWorld, town_id: TownId) -> Option<TitleId> {
    let town = world.town(town_id)?;
    if !town.alive {
        return None;
    }
    Some(top_liege(world, town.barony_title))
}

/// Returns `true` if `town_id`'s Barony is directly held by its top-level independent sovereign
/// (strictly mutually exclusive with being a vassal holding!).
pub fn is_crown_domain(world: &SimWorld, town_id: TownId) -> bool {
    let Some(town) = world.town(town_id) else {
        return false;
    };
    if !town.alive {
        return false;
    }
    let barony_id = town.barony_title;
    let top_id = top_liege(world, barony_id);
    if barony_id == top_id {
        return true;
    }
    let barony_holder = world.title(barony_id).and_then(|t| t.holder);
    let top_holder = world.title(top_id).and_then(|t| t.holder);
    barony_holder.is_some() && barony_holder == top_holder
}

/// Returns the authoritative display ruler title derived strictly from `TitleGraph`
/// (`GovernmentForm`, `TitleTier`, and `de_facto_liege.is_some()`). Never uses cached strings.
pub fn displayed_ruler_title(world: &SimWorld, title_id: TitleId) -> &'static str {
    let Some(t) = world.title(title_id) else {
        return "Ruler";
    };
    let is_vassal = t.de_facto_liege.is_some();
    t.government.ruler_title(t.tier, is_vassal)
}

/// Returns all living towns inside the top-level independent realm of `realm_id`.
pub fn realm_towns(world: &SimWorld, realm_id: TitleId) -> Vec<TownId> {
    let top = top_liege(world, realm_id);
    world
        .towns
        .iter()
        .filter(|t| t.alive && top_liege(world, t.barony_title) == top)
        .map(|t| t.id)
        .collect()
}

/// Returns all living towns whose Barony sits directly or indirectly under `title_id` (inclusive).
pub fn subordinate_towns(world: &SimWorld, title_id: TitleId) -> Vec<TownId> {
    world
        .towns
        .iter()
        .filter(|t| t.alive && title_is_under_or_eq(world, t.barony_title, title_id))
        .map(|t| t.id)
        .collect()
}

/// Returns `true` if `child` equals `ancestor` or walks up via `de_facto_liege` to `ancestor`.
pub fn title_is_under_or_eq(world: &SimWorld, child: TitleId, ancestor: TitleId) -> bool {
    let mut cur = child;
    for _ in 0..8 {
        if cur == ancestor {
            return true;
        }
        let Some(t) = world.title(cur) else {
            break;
        };
        let Some(p) = t.de_facto_liege else {
            break;
        };
        if p == cur {
            break;
        }
        cur = p;
    }
    false
}

/// Returns all active non-Crown-Domain vassal titles inside `realm_id`'s top realm.
pub fn realm_vassal_titles(world: &SimWorld, realm_id: TitleId) -> Vec<TitleId> {
    let top = top_liege(world, realm_id);
    let top_holder = world.title(top).and_then(|t| t.holder);
    world
        .titles
        .iter()
        .filter(|t| {
            t.dissolved_year.is_none()
                && t.id != top
                && top_liege(world, t.id) == top
                && t.holder.is_some()
                && t.holder != top_holder
        })
        .map(|t| t.id)
        .collect()
}

/// Returns active direct vassal titles of `liege_id` (excluding Crown Domain titles held by same holder).
pub fn direct_vassal_titles(world: &SimWorld, liege_id: TitleId) -> Vec<TitleId> {
    let liege_holder = world.title(liege_id).and_then(|t| t.holder);
    world
        .titles
        .iter()
        .filter(|t| {
            t.dissolved_year.is_none()
                && t.de_facto_liege == Some(liege_id)
                && t.holder.is_some()
                && t.holder != liege_holder
        })
        .map(|t| t.id)
        .collect()
}

/// Returns all active living-town Baronies directly held by `person_id`.
pub fn domain_baronies(world: &SimWorld, person_id: PersonId) -> Vec<TitleId> {
    world
        .titles
        .iter()
        .filter(|t| {
            t.dissolved_year.is_none()
                && t.tier == TitleTier::Barony
                && t.holder == Some(person_id)
                && t.town_id
                    .is_some_and(|tid| world.town(tid).is_some_and(|town| town.alive))
        })
        .map(|t| t.id)
        .collect()
}

/// Returns the ruler's Domain Limit: Chief/Baron 2, Duke 3, King 3, Emperor 4 (+1 Stewardship/Leadership).
pub fn domain_limit(world: &SimWorld, person_id: PersonId) -> usize {
    let base = match primary_title(world, person_id)
        .and_then(|tid| world.title(tid))
        .map(|t| t.tier)
    {
        Some(TitleTier::Empire) => 4,
        Some(TitleTier::Kingdom) | Some(TitleTier::Duchy) => 3,
        _ => 2,
    };
    let skill_bonus = world
        .person(person_id)
        .map(|p| {
            let mut b = 0usize;
            if p.skills.leadership >= 65 || p.skills.trading >= 65 {
                b += 1;
            }
            if p.traits.contains(&Trait::Diligent) {
                b += 1;
            }
            b
        })
        .unwrap_or(0);
    base + skill_bonus
}

/// Returns the living capital town of `realm_id`, falling back to any living subordinate town.
pub fn realm_capital_town(world: &SimWorld, realm_id: TitleId) -> Option<TownId> {
    if let Some(t) = world.title(realm_id) {
        if let Some(cap) = t.capital_town {
            if world.town(cap).is_some_and(|town| {
                town.alive && title_is_under_or_eq(world, town.barony_title, realm_id)
            }) {
                return Some(cap);
            }
        }
        if let Some(tid) = t.town_id {
            if world.town(tid).is_some_and(|town| {
                town.alive && title_is_under_or_eq(world, town.barony_title, realm_id)
            }) {
                return Some(tid);
            }
        }
    }
    subordinate_towns(world, realm_id).into_iter().next()
}

/// Strips redundant tier prefixes so `"Empire of Kingdom of X"` NEVER occurs!
pub fn strip_tier_prefix(raw: &str) -> String {
    let mut s = raw.trim();
    let prefixes = [
        "De Jure Empire of ",
        "de jure empire of ",
        "Vassal Kingdom of ",
        "Grand Confederation of ",
        "Grand Commonwealth of ",
        "Great Clan Union of ",
        "Maritime Republic of ",
        "Chartered League of ",
        "Grand Republic of ",
        "Grand Duchy of ",
        "Grand Commune of ",
        "People's Commune of ",
        "Free Commune of ",
        "Free Commons of ",
        "Free Republic of ",
        "Great Khanate of ",
        "Steppe Khanate of ",
        "Holy Dominion of ",
        "Merchant League of ",
        "High Chiefdom of ",
        "Confederation of ",
        "Thalassocracy of ",
        "Commonwealth of ",
        "Clan Union of ",
        "High Clan of ",
        "Trade Port of ",
        "Horde Camp of ",
        "Free Town of ",
        "Free City of ",
        "Clan Hold of ",
        "Holy See of ",
        "Clan March of ",
        "Principality of ",
        "Archduchy of ",
        "Khaganate of ",
        "Bishopric of ",
        "Theocracy of ",
        "Chiefdom of ",
        "Empire of ",
        "Kingdom of ",
        "Republic of ",
        "Khanate of ",
        "Commune of ",
        "Parish of ",
        "Duchy of ",
        "Barony of ",
        "County of ",
        "Ulus of ",
        "Emperor of ",
        "King of ",
        "Duke of ",
        "Count of ",
        "Baron of ",
    ];
    loop {
        let mut changed = false;
        for p in prefixes {
            if let Some(rest) = s.strip_prefix(p) {
                s = rest.trim();
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // Strip any accidental parenthetical suffix like " (Bothorp)"
    if let Some(idx) = s.find(" (") {
        s = s[..idx].trim();
    }
    if s.is_empty() || s.eq_ignore_ascii_case("nameless") {
        "Aldermere".to_string()
    } else {
        s.to_string()
    }
}

/// Ensures `candidate` is unique among all active (non-dissolved) titles, never appending
/// malformed parenthetical suffixes (`" (Town)"`) -> `duplicate_or_malformed_realm_names == 0`.
pub fn ensure_unique_realm_name(
    world: &SimWorld,
    candidate: &str,
    exclude_title_id: Option<TitleId>,
) -> String {
    let clean = match candidate.find(" (") {
        Some(idx) => candidate[..idx].trim().to_string(),
        None => candidate.trim().to_string(),
    };
    let is_taken = |name: &str| -> bool {
        world.titles.iter().any(|t| {
            t.dissolved_year.is_none()
                && Some(t.id) != exclude_title_id
                && t.name.eq_ignore_ascii_case(name)
        })
    };
    if !is_taken(&clean) {
        return clean;
    }
    let qualifiers = [
        "High", "Grand", "Outer", "Upper", "Lower", "New", "Old", "Crown", "East", "West",
        "North", "South",
    ];
    for q in qualifiers {
        let alt = format!("{} {}", q, clean);
        if !is_taken(&alt) {
            return alt;
        }
    }
    for num in ["II", "III", "IV", "V", "VI"] {
        let alt = format!("{} {}", clean, num);
        if !is_taken(&alt) {
            return alt;
        }
    }
    format!("{} March", clean)
}

/// Formats a canonical title name for `(tier, gov, base_name)` without ever duplicating tier prefixes.
/// Formats a canonical title name for `(tier, gov, base_name)` using `GovernmentForm::tier_prefix`
/// without ever duplicating tier prefixes.
pub fn format_title_name(tier: TitleTier, gov: GovernmentForm, raw_base: &str) -> String {
    let base = strip_tier_prefix(raw_base);
    match tier {
        TitleTier::Barony => base,
        TitleTier::Duchy | TitleTier::Kingdom | TitleTier::Empire => {
            format!("{} of {}", gov.tier_prefix(tier), base)
        }
    }
}

/// Cuts `pacification_dread` by ~55% (`d = d * 45 / 100`) on all living towns in `realm_id`
/// whenever a sovereign dies or is replaced/deposed so succession crises feel genuinely tense.
pub fn apply_succession_dread_shock(world: &mut SimWorld, realm_id: TitleId) {
    let towns = realm_towns(world, realm_id);
    for tid in towns {
        if let Some(tw) = world.town_mut(tid) {
            if tw.alive && tw.pacification_dread > 0 {
                tw.pacification_dread = ((tw.pacification_dread as u16 * 45) / 100) as u8;
            }
        }
    }
}

/// Adds Aggressive Expansion `threat` (`0..=100`) to `realm_id`'s top sovereign title.
pub fn add_realm_threat(world: &mut SimWorld, realm_id: TitleId, delta: u8) {
    if delta == 0 {
        return;
    }
    let top = top_liege(world, realm_id);
    if let Some(t) = world.title_mut(top) {
        if t.dissolved_year.is_none() {
            t.threat = t.threat.saturating_add(delta).min(100);
        }
    }
}

/// Guarantees that a living ruler's `home_town` is inside their ruled title / top realm
/// (`ruler_living_outside_ruled_realm == 0`), while preserving temporary field visits via `activity`.
pub fn ensure_ruler_residency(world: &mut SimWorld, person_id: PersonId, primary_title: TitleId) {
    let Some(home_town) = world
        .person(person_id)
        .filter(|p| p.alive)
        .map(|p| p.home_town)
    else {
        return;
    };
    let Some(title) = world.title(primary_title) else {
        return;
    };
    if title.dissolved_year.is_some() || title.holder != Some(person_id) {
        return;
    }
    let ruled_top = top_liege(world, primary_title);
    let home_top = town_top_realm(world, home_town);
    let home_alive = world.town(home_town).is_some_and(|t| t.alive);
    let home_owned = home_alive
        && (home_top == Some(primary_title)
            || home_top == Some(ruled_top)
            || title.town_id == Some(home_town)
            || title.capital_town == Some(home_town));
    if home_owned {
        return;
    }

    let target_town = realm_capital_town(world, primary_title)
        .filter(|&tid| world.town(tid).is_some_and(|t| t.alive))
        .or_else(|| {
            title
                .town_id
                .filter(|&tid| world.town(tid).is_some_and(|t| t.alive))
        })
        .or_else(|| subordinate_towns(world, primary_title).into_iter().next())
        .or_else(|| realm_towns(world, ruled_top).into_iter().next());

    let Some(dest_tid) = target_town else {
        return;
    };
    let center = world.town(dest_tid).map(|t| t.center).unwrap_or((1, 1));
    if let Some(old_tw) = world.town_mut(home_town) {
        old_tw.residents.retain(|&pid| pid != person_id);
    }
    if let Some(new_tw) = world.town_mut(dest_tid) {
        if !new_tw.residents.contains(&person_id) {
            new_tw.residents.push(person_id);
        }
    }
    if let Some(p) = world.person_mut(person_id) {
        p.home_town = dest_tid;
        p.workplace = None;
        if p.exiled_from == Some(dest_tid) {
            p.exiled_from = None;
        }
        // Only relocate physical tile when in-town or exiled; preserve temporary travel/army/prison activity.
        if matches!(
            p.activity,
            ActivityMode::InTown { .. } | ActivityMode::WildernessExile { .. }
        ) {
            p.tile = center;
            p.prev_tile = center;
            p.activity = ActivityMode::InTown {
                task: crate::types::TownTask::Governing,
            };
        }
    }
}

/// Tenure Loyalty independence desire modifier: starts at `+10` for an untried monarch,
/// decreases `-2/yr` down to `-30` loyal tenure bonus, and resets immediately on ruler change!
pub fn tenure_loyalty_modifier(world: &SimWorld, title_id: TitleId) -> i16 {
    let yrs = world
        .title(title_id)
        .map(|t| t.tenure_years_under_liege)
        .unwrap_or(0);
    (10i16 - (yrs as i16).saturating_mul(2)).clamp(-30, 10)
}

/// Computes composite vassal Independence Desire (`-100..=150`) driving factions and diplomacy.
pub fn independence_desire(world: &SimWorld, title_id: TitleId) -> i16 {
    let Some(t) = world.title(title_id) else {
        return 0;
    };
    let top_id = top_liege(world, title_id);
    if title_id == top_id || t.dissolved_year.is_some() {
        return 0;
    }
    let Some(top) = world.title(top_id) else {
        return 0;
    };
    if t.holder == top.holder {
        return 0; // Crown Domain never wants independence!
    }
    let (Some(v_holder), Some(l_holder)) = (t.holder, top.holder) else {
        return 0;
    };

    let mut desire: i16 = 10;
    desire += tenure_loyalty_modifier(world, title_id);

    // De Jure loyalty vs non-De Jure friction
    let is_de_jure = t.de_jure_liege == Some(top_id)
        || t.de_jure_liege
            .and_then(|dj| world.title(dj))
            .is_some_and(|djt| djt.de_jure_liege == Some(top_id));
    if is_de_jure {
        desire -= 18;
    } else {
        desire += 10;
    }

    // Personal opinion of liege
    let opinion = crate::people::compute_opinion_breakdown(world, v_holder, l_holder).total;
    desire -= opinion / 3;

    // Post-defeat 12-year lockdown (-40 desire)
    if t.crushed_rebellion_until_year
        .is_some_and(|until| world.clock.year < until)
    {
        desire -= 40;
    }

    // Voluntary Fealty 5-year honeymoon (0 revolts within 5 yrs!)
    if t.fealty_sworn_year
        .is_some_and(|yr| world.clock.year < yr.saturating_add(5))
    {
        desire -= 60;
    }

    // Contract & Crown Authority burden
    if let Some(ref c) = t.vassal_contract {
        match c.tax {
            ObligationLevel::High => desire += 10,
            ObligationLevel::Low => desire -= 6,
            ObligationLevel::Normal => {}
        }
        match c.levy {
            ObligationLevel::High => desire += 10,
            ObligationLevel::Low => desire -= 6,
            ObligationLevel::Normal => {}
        }
    }
    match top.crown_authority {
        AuthorityLevel::High => desire += 10,
        AuthorityLevel::Low => desire -= 5,
        AuthorityLevel::Medium => {}
    }

    // Cultural & Religious friction + personality
    if let (Some(vp), Some(lp)) = (world.person(v_holder), world.person(l_holder)) {
        if vp.culture_id != lp.culture_id {
            desire += 8;
        }
        let rel_protected = t
            .vassal_contract
            .as_ref()
            .is_some_and(|c| c.rights.contains(&SpecialRight::ReligiousProtection));
        if vp.faith_id != lp.faith_id && !rel_protected {
            desire += 12;
        }
        if vp.traits.contains(&Trait::Ambitious) {
            desire += 14;
        }
        if vp.traits.contains(&Trait::Brave) {
            desire += 6;
        }
        if vp.traits.contains(&Trait::Content) {
            desire -= 20;
        }
        if vp.traits.contains(&Trait::Cautious) {
            desire -= 8;
        }
        desire += (vp.mind.ambitious_vs_content as i16) / 10;
    }

    // Liege Administrative Decadence, Legitimacy stability/crisis, Distance strain & Mythic bonuses
    desire += (top.administrative_decadence as i16) / 3;
    if top.legitimacy < 50 {
        desire += (50 - top.legitimacy as i16) / 2;
    } else if top.legitimacy >= 80 && top.administrative_decadence <= 20 {
        desire -= 32;
    } else if top.legitimacy >= 65 && top.administrative_decadence <= 30 {
        desire -= 24;
    } else if top.legitimacy >= 80 {
        desire -= 10;
    }
    if let Some(cap_id) = realm_capital_town(world, top_id) {
        if let Some(site_id) = world.town(cap_id).and_then(|town| town.mythic_site) {
            if world
                .mythic_sites
                .get(site_id.index())
                .is_some_and(|s| s.kind == SiteKind::CrownOfStones)
            {
                desire -= 8;
            }
        }
        if let Some(v_cap) = realm_capital_town(world, title_id) {
            if let (Some(ct), Some(vt)) = (world.town(cap_id), world.town(v_cap)) {
                let dist = ct.center.0.abs_diff(vt.center.0).max(ct.center.1.abs_diff(vt.center.1));
                if ct.landmass_id != 0 && vt.landmass_id != 0 && ct.landmass_id != vt.landmass_id {
                    desire += 14;
                } else if dist > 40 {
                    desire += ((dist - 40) / 5).min(16) as i16;
                }
            }
        }
    }
    if let Some(lp) = world.person(l_holder) {
        let has_sunless_crown = lp.artifacts.iter().any(|&aid| {
            world
                .artifacts
                .get(aid.index())
                .is_some_and(|a| a.kind == crate::types::ArtifactKind::CrownOfTheSunlessKing)
        });
        if has_sunless_crown {
            desire -= 10;
        }
    }

    // Overseas colonial autonomy pressure
    if let Some(tid) = t.town_id {
        if let Some(town) = world.town(tid) {
            desire += (town.colonial_autonomy_desire as i16) / 2;
        }
    }

    desire.clamp(-100, 150)
}

// ============================================================================
// Atomic Graph Mutators (Bug Prevention By Construction)
// ============================================================================

/// Atomically updates a title's `de_facto_liege`, enforcing cycle freedom, strict tier ordering,
/// active liege check, `TownLockLedger` (12y truce absolute, 10y fealty lock waived ONLY on
/// explicit contract breach), and Crown Domain vs Vassal mutual exclusivity.
pub fn set_liege(
    world: &mut SimWorld,
    vassal: TitleId,
    new_liege: Option<TitleId>,
) -> Result<(), String> {
    set_liege_checked(world, vassal, new_liege, false)
}

/// Checked variant of `set_liege` allowing an explicit `contract_breached` flag to waive a
/// 10-year fealty lock (active 12-year truces and crushed-rebellion lockdowns remain ABSOLUTE).
pub fn set_liege_checked(
    world: &mut SimWorld,
    vassal: TitleId,
    new_liege: Option<TitleId>,
    contract_breached: bool,
) -> Result<(), String> {
    if new_liege == Some(vassal) {
        return Err("A title cannot be its own vassal.".to_string());
    }
    let Some(vassal_tier) = world.title(vassal).map(|t| t.tier) else {
        return Err("Unknown vassal title.".to_string());
    };
    let vassal_holder = world.title(vassal).and_then(|t| t.holder);
    let old_top = top_liege(world, vassal);

    // Unbypassable TownLockLedger gate whenever a title attempts to become independent!
    if new_liege.is_none() && old_top != vassal {
        let old_top_alive = world
            .title(old_top)
            .is_some_and(|t| t.dissolved_year.is_none());
        if old_top_alive {
            let year = world.clock.year;
            let sub_towns = subordinate_towns(world, vassal);
            for tid in sub_towns {
                world
                    .town_locks
                    .can_town_secede_or_rebel(tid, old_top, year, contract_breached)
                    .map_err(|e| e.to_string())?;
            }
        }
    }

    if let Some(liege_id) = new_liege {
        let Some(lt) = world.title(liege_id) else {
            return Err("Unknown liege title.".to_string());
        };
        if lt.dissolved_year.is_some() {
            return Err("Cannot swear fealty to a dissolved title.".to_string());
        }
        if lt.tier <= vassal_tier {
            return Err("Liege title must outrank vassal title.".to_string());
        }
        // Strict cycle check walking upward
        let mut cursor = Some(liege_id);
        let mut seen = BTreeSet::new();
        while let Some(cid) = cursor {
            if cid == vassal || !seen.insert(cid) {
                return Err("Liege cycle detected.".to_string());
            }
            cursor = world.title(cid).and_then(|t| t.de_facto_liege);
        }
    }

    if let Some(t) = world.title_mut(vassal) {
        t.de_facto_liege = new_liege;
        t.tenure_years_under_liege = 0;
    }

    // Enforce strict Crown Domain vs Vassal mutual exclusivity AND never put a vassal_contract
    // on a subordinate title held by the SAME person as its immediate `de_facto_liege` (e.g., a
    // Vassal Duke holding a Barony inside their own Duchy).
    let top_id = top_liege(world, vassal);
    let top_holder = world.title(top_id).and_then(|t| t.holder);
    let direct_liege_holder = new_liege.and_then(|lid| world.title(lid)).and_then(|t| t.holder);
    let is_domain = new_liege.is_none() || (vassal_holder.is_some() && vassal_holder == top_holder);
    let same_as_direct_liege =
        vassal_holder.is_some() && vassal_holder == direct_liege_holder;
    if let Some(t) = world.title_mut(vassal) {
        if is_domain || same_as_direct_liege {
            t.vassal_contract = None;
        } else if t.vassal_contract.is_none() {
            t.vassal_contract = Some(FeudalContract::default());
        }
    }
    if is_domain {
        for f in &mut world.factions {
            f.member_titles.remove(&vassal);
        }
    }
    Ok(())
}

/// Atomically transfers `title_id` to `new_holder`, updating `SocialRole`, stripping tenant labor,
/// resetting vassal Tenure Loyalty under `title_id`, and syncing Crown Domain vs Vassal state.
pub fn grant_title(
    world: &mut SimWorld,
    title_id: TitleId,
    new_holder: PersonId,
) -> Result<(), String> {
    let Some(new_age) = world
        .person(new_holder)
        .filter(|p| p.alive)
        .map(|p| p.age)
    else {
        return Err("Recipient must be alive.".to_string());
    };
    let (old_holder, town_opt) = match world.title(title_id) {
        Some(t) if t.dissolved_year.is_none() => (t.holder, t.town_id),
        Some(_) => return Err("Cannot grant a dissolved title.".to_string()),
        None => return Err("Unknown title.".to_string()),
    };

    if let Some(t) = world.title_mut(title_id) {
        t.holder = Some(new_holder);
        t.tenure_years_under_liege = 0;
        if new_age >= 16 {
            t.regent = None;
        }
    }

    // Reset Tenure Loyalty (+10 untried monarch) on all subordinate titles when liege holder changes,
    // and apply -55% succession dread shock on independent crown replacement/deposition!
    if old_holder != Some(new_holder) {
        for t in &mut world.titles {
            if t.dissolved_year.is_none() && t.de_facto_liege == Some(title_id) {
                t.tenure_years_under_liege = 0;
            }
        }
        if old_holder.is_some()
            && world
                .title(title_id)
                .is_some_and(|t| t.de_facto_liege.is_none())
        {
            apply_succession_dread_shock(world, title_id);
        }
    }

    // Relocate recipient into granted barony town if they have no higher capital
    if let Some(tid) = town_opt {
        if world.town(tid).is_some_and(|town| town.alive) {
            let old_home = world.person(new_holder).map(|p| p.home_town);
            let center = world.town(tid).map(|town| town.center).unwrap_or((1, 1));
            let already_higher = primary_title(world, new_holder)
                .and_then(|pt| world.title(pt))
                .is_some_and(|pt| pt.tier > TitleTier::Barony);
            if !already_higher && old_home != Some(tid) {
                if let Some(oh) = old_home {
                    if let Some(ot) = world.town_mut(oh) {
                        ot.residents.retain(|&pid| pid != new_holder);
                    }
                }
                if let Some(nt) = world.town_mut(tid) {
                    if !nt.residents.contains(&new_holder) {
                        nt.residents.push(new_holder);
                    }
                }
                if let Some(p) = world.person_mut(new_holder) {
                    p.home_town = tid;
                    p.workplace = None;
                    if matches!(p.activity, ActivityMode::InTown { .. } | ActivityMode::WildernessExile { .. }) {
                        p.tile = center;
                        p.activity = ActivityMode::InTown {
                            task: crate::types::TownTask::Governing,
                        };
                    }
                }
            }
            if let Some(p) = world.person_mut(new_holder) {
                if p.exiled_from == Some(tid) {
                    p.exiled_from = None;
                }
            }
        }
    }

    // Sync SocialRole & strip all tenant/menial labor
    if new_age >= 16 {
        if let Some(primary) = primary_title(world, new_holder) {
            crate::people::promote_to_ruler_or_noble(
                world,
                new_holder,
                SocialRole::Ruler {
                    primary_title: primary,
                },
            );
            ensure_ruler_residency(world, new_holder, primary);
        }
    } else {
        // Child monarch stays SocialRole::Child with zero tenant labor and receives a Regent
        for prop in &mut world.properties {
            prop.tenants.retain(|&pid| pid != new_holder);
            prop.apprentices.retain(|&pid| pid != new_holder);
        }
        if let Some(primary) = primary_title(world, new_holder) {
            ensure_ruler_residency(world, new_holder, primary);
        }
        ensure_regent_for_title(world, title_id);
    }

    // Sync or demote former holder immediately so `duplicate_title_rulers == 0`
    // and `ruler_living_outside_ruled_realm == 0` hold atomically after every transfer!
    if let Some(oh) = old_holder {
        if oh != new_holder {
            if let Some(rem_pt) = primary_title(world, oh) {
                if world.person(oh).is_some_and(|p| p.alive && p.age >= 16) {
                    crate::people::promote_to_ruler_or_noble(
                        world,
                        oh,
                        SocialRole::Ruler {
                            primary_title: rem_pt,
                        },
                    );
                }
                ensure_ruler_residency(world, oh, rem_pt);
            } else {
                let has_estate = world.person(oh).is_some_and(|p| {
                    p.owned_properties.iter().any(|&prid| {
                        world
                            .properties
                            .get(prid.index())
                            .is_some_and(|pr| pr.is_noble_estate)
                    })
                });
                if let Some(p) = world.person_mut(oh) {
                    if p.alive && matches!(p.role, SocialRole::Ruler { .. }) {
                        let house = p.house_id;
                        p.role = if has_estate {
                            SocialRole::LandedNoble { house }
                        } else {
                            SocialRole::ImpoverishedGentry { house }
                        };
                    }
                }
            }
        }
    }

    // Sync Crown Domain vs Vassal mutual exclusivity on title_id AND all direct subordinate titles
    sync_title_contract_and_parent(world, title_id);
    let direct_children: Vec<TitleId> = world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none() && t.de_facto_liege == Some(title_id))
        .map(|t| t.id)
        .collect();
    for child_id in direct_children {
        sync_title_contract_and_parent(world, child_id);
    }
    Ok(())
}

/// Revokes `title_id` into `revoker`'s Crown Domain (zero tyranny if old holder has
/// `traitor_revocation_cause`). Immediately clears old vassal contract and faction links.
pub fn revoke_title(
    world: &mut SimWorld,
    title_id: TitleId,
    revoker: PersonId,
) -> Result<(), String> {
    if !world.person(revoker).is_some_and(|p| p.alive) {
        return Err("Revoker must be alive.".to_string());
    }
    let top_id = top_liege(world, title_id);
    let (old_holder, title_name, has_protection, town_opt) = match world.title(title_id) {
        Some(t) if t.dissolved_year.is_none() => (
            t.holder,
            t.name.clone(),
            t.vassal_contract
                .as_ref()
                .is_some_and(|c| c.rights.contains(&SpecialRight::TitleRevocationProtection)),
            t.town_id.or(t.capital_town),
        ),
        _ => return Err("Title does not exist or is dissolved.".to_string()),
    };

    let top_holder = world.title(top_id).and_then(|t| t.holder);
    if top_holder != Some(revoker) {
        return Err("Only the realm's sovereign may revoke this title.".to_string());
    }
    let Some(victim) = old_holder else {
        return Err("Title has no current holder.".to_string());
    };
    if victim == revoker {
        return Err("Title is already in your Crown Domain.".to_string());
    }

    let is_traitor = world
        .person(victim)
        .is_some_and(|p| p.traitor_revocation_cause);
    if has_protection && !is_traitor {
        return Err("Feudal contract protects this vassal from title revocation.".to_string());
    }

    // Clear traitor flag & remove from factions before taking into Crown Domain
    let year = world.clock.year;
    if let Some(vp) = world.person_mut(victim) {
        vp.traitor_revocation_cause = false;
        vp.claims.push(TitleClaim {
            title_id,
            strong: true,
            acquired_year: year,
        });
    }
    for f in &mut world.factions {
        f.member_titles.remove(&title_id);
        if f.leader_id == victim {
            f.active = !f.member_titles.is_empty();
        }
    }

    // Reparent directly to sovereign's top realm if currently under another vassal
    if let Some(t) = world.title(title_id) {
        if t.de_facto_liege != Some(top_id) && t.tier < world.title(top_id).map(|x| x.tier).unwrap_or(TitleTier::Barony) {
            let _ = set_liege(world, title_id, Some(top_id));
        }
    }
    grant_title(world, title_id, revoker)?;

    // Opinion & Tyranny consequences
    crate::people::add_opinion_modifier(
        world,
        victim,
        revoker,
        "Revoked my title".to_string(),
        -55,
        Some(25),
    );
    if !is_traitor {
        // Tyrannical revocation spikes Aggressive Expansion threat and angers all other vassals
        add_realm_threat(world, top_id, 10);
        let vassals = realm_vassal_titles(world, top_id);
        let mut penalized = BTreeSet::new();
        for vt in vassals {
            if let Some(vh) = world.title(vt).and_then(|t| t.holder) {
                if vh != revoker && penalized.insert(vh) {
                    crate::people::add_opinion_modifier(
                        world,
                        vh,
                        revoker,
                        "Tyrannical title revocation".to_string(),
                        -25,
                        Some(12),
                    );
                }
            }
        }
        if let Some(top_t) = world.title_mut(top_id) {
            top_t.legitimacy = top_t.legitimacy.saturating_sub(12);
        }
    } else {
        if let Some(top_t) = world.title_mut(top_id) {
            top_t.legitimacy = (top_t.legitimacy + 5).min(100);
        }
    }

    let revoker_name = world.full_name(revoker);
    let victim_name = world.full_name(victim);
    let tile = town_opt.and_then(|tid| world.town(tid).map(|t| t.center));
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Politics,
        is_traitor,
        if is_traitor {
            format!(
                "{} revoked {} from the traitor {}",
                revoker_name, title_name, victim_name
            )
        } else {
            format!(
                "{} revoked {} from {}",
                revoker_name, title_name, victim_name
            )
        },
        if is_traitor {
            "Lawful punishment for rebellion or treason (zero tyranny).".to_string()
        } else {
            "Unprovoked crown seizure sparking noble resentment.".to_string()
        },
        town_opt,
        tile,
        vec![revoker, victim],
        None,
    );

    Ok(())
}

/// Creates a new De Jure Duchy covering `towns` (2+ neighboring towns) and grants it to `recipient`.
/// Enforces Crown Domain exclusivity so the sovereign's capital is never placed under a vassal Duke.
pub fn create_and_grant_duchy(
    world: &mut SimWorld,
    grantor: PersonId,
    towns: &[TownId],
    recipient: PersonId,
) -> Result<TitleId, String> {
    if !world.person(grantor).is_some_and(|p| p.alive) {
        return Err("Grantor must be alive.".to_string());
    }
    if !world
        .person(recipient)
        .is_some_and(|p| p.alive && p.age >= 16)
    {
        return Err("Duchy recipient must be a living adult.".to_string());
    }
    let Some(grantor_primary) = primary_title(world, grantor) else {
        return Err("Grantor holds no title.".to_string());
    };
    let mut top_id = top_liege(world, grantor_primary);
    if world.title(top_id).and_then(|t| t.holder) != Some(grantor) {
        return Err("Only an independent sovereign can create a Duchy.".to_string());
    }

    let top_cap = realm_capital_town(world, top_id);
    let valid_towns: Vec<TownId> = towns
        .iter()
        .copied()
        .filter(|&tid| {
            world.town(tid).is_some_and(|t| t.alive)
                && town_top_realm(world, tid) == Some(top_id)
                && (recipient == grantor || Some(tid) != top_cap)
        })
        .collect();
    if valid_towns.len() < 2 {
        return Err("Creating a Duchy requires at least 2 valid towns in the realm.".to_string());
    }

    // Ensure sovereign's top title is at least Kingdom tier so Duchy sits cleanly beneath it
    if world.title(top_id).map(|t| t.tier).unwrap_or(TitleTier::Barony) < TitleTier::Kingdom {
        top_id = promote_realm_to_tier(world, top_id, TitleTier::Kingdom)?;
    }

    let (gov, color_idx) = world
        .title(top_id)
        .map(|t| (t.government, t.color_idx))
        .unwrap_or((GovernmentForm::FeudalMonarchy, 1));
    let lead_town = valid_towns[0];
    let lead_name = world
        .town(lead_town)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "Highmarch".to_string());
    let raw_duchy_name = format_title_name(TitleTier::Duchy, gov, &lead_name);
    let duchy_name = ensure_unique_realm_name(world, &raw_duchy_name, None);
    let duchy_id = TitleId(world.titles.len() as u32);
    let is_vassal_duchy = recipient != grantor;
    let distinct_duchy_color =
        pick_distinct_realm_color(world, ((color_idx as usize + world.titles.len()) % 24) as u8);

    world.titles.push(Title {
        id: duchy_id,
        tier: TitleTier::Duchy,
        name: duchy_name.clone(),
        color_idx: distinct_duchy_color,
        holder: Some(recipient),
        de_facto_liege: Some(top_id),
        de_jure_liege: Some(top_id),
        town_id: None,
        capital_town: Some(lead_town),
        government: gov,
        succession_law: SuccessionLaw::Primogeniture,
        crown_authority: AuthorityLevel::Medium,
        tax_law: ObligationLevel::Normal,
        levy_law: ObligationLevel::Normal,
        religious_policy_zealous: false,
        vassal_contract: if is_vassal_duchy {
            Some(FeudalContract::default())
        } else {
            None
        },
        de_jure_drift: None,
        tenure_years_under_liege: 0,
        crushed_rebellion_until_year: None,
        fealty_sworn_year: Some(world.clock.year),
        golden_age_years: 0,
        de_jure_cemented: false,
        legitimacy: 75,
        administrative_decadence: 0,
        regent: None,
        council: CouncilSeats::default(),
        war_directive: WarDirective::Auto,
        created_year: world.clock.year,
        dissolved_year: None,
        founder_name: world.full_name(grantor),
        peak_towns: valid_towns.len() as u16,
        peak_tier: TitleTier::Duchy,
        fall_cause: None,
        rally_cooldown_days: 0,
        last_law_change_year: 0,
        threat: 0,
        herd_strength: 0,
        vassal_obedience: 75,
    });

    // Attach constituent baronies cleanly without ever putting sovereign's Crown Domain under a vassal!
    for &tid in &valid_towns {
        let Some(barony_id) = world.town(tid).map(|t| t.barony_title) else {
            continue;
        };
        if let Some(bt) = world.title_mut(barony_id) {
            bt.de_jure_liege = Some(duchy_id);
        }
        let b_holder = world.title(barony_id).and_then(|t| t.holder);
        if is_vassal_duchy && b_holder == Some(grantor) {
            // Transfer the barony to the new Duke so it is cleanly Vassal, never Crown Domain under a vassal
            let _ = grant_title(world, barony_id, recipient);
        }
        let _ = set_liege(world, barony_id, Some(duchy_id));
    }

    if let Some(primary) = primary_title(world, recipient) {
        crate::people::promote_to_ruler_or_noble(
            world,
            recipient,
            SocialRole::Ruler {
                primary_title: primary,
            },
        );
    }
    if is_vassal_duchy {
        crate::people::add_opinion_modifier(
            world,
            recipient,
            grantor,
            "Granted me a Duchy".to_string(),
            40,
            Some(25),
        );
    }

    world.counters.de_jure_duchies_created =
        world.counters.de_jure_duchies_created.saturating_add(1);
    let tile = world.town(lead_town).map(|t| t.center);
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Politics,
        true,
        format!(
            "{} created and granted {} to {}",
            world.full_name(grantor),
            duchy_name,
            world.full_name(recipient)
        ),
        format!(
            "Organized {} under a new De Jure Duchy.",
            text::plural(valid_towns.len(), "town", "towns")
        ),
        Some(lead_town),
        tile,
        vec![grantor, recipient],
        None,
    );
    Ok(duchy_id)
}

/// Creates a Vassal Kingdom under an Empire covering `duchies` and grants it to `recipient`.
pub fn create_and_grant_vassal_kingdom(
    world: &mut SimWorld,
    grantor: PersonId,
    duchies: &[TitleId],
    recipient: PersonId,
) -> Result<TitleId, String> {
    if !world.person(grantor).is_some_and(|p| p.alive) {
        return Err("Grantor must be alive.".to_string());
    }
    if !world
        .person(recipient)
        .is_some_and(|p| p.alive && p.age >= 16)
        || recipient == grantor
    {
        return Err("Vassal Kingdom recipient must be a living adult vassal.".to_string());
    }
    let Some(grantor_primary) = primary_title(world, grantor) else {
        return Err("Grantor holds no title.".to_string());
    };
    let top_id = top_liege(world, grantor_primary);
    let Some(top_tier) = world.title(top_id).map(|t| t.tier) else {
        return Err("Unknown sovereign title.".to_string());
    };
    if top_tier != TitleTier::Empire {
        return Err("Only an Emperor may create and grant a Vassal Kingdom.".to_string());
    }
    if world.title(top_id).and_then(|t| t.holder) != Some(grantor) {
        return Err("Only the Emperor may grant a Vassal Kingdom.".to_string());
    }

    let top_cap = realm_capital_town(world, top_id);
    let valid_duchies: Vec<TitleId> = duchies
        .iter()
        .copied()
        .filter(|&did| {
            world.title(did).is_some_and(|d| {
                d.dissolved_year.is_none()
                    && d.tier == TitleTier::Duchy
                    && top_liege(world, did) == top_id
                    && d.holder != Some(grantor)
                    && !subordinate_towns(world, did)
                        .iter()
                        .any(|&tid| Some(tid) == top_cap)
            })
        })
        .collect();
    if valid_duchies.is_empty() {
        return Err("Select at least one non-capital Duchy to form a Vassal Kingdom.".to_string());
    }

    let lead_duchy = valid_duchies[0];
    let lead_cap = realm_capital_town(world, lead_duchy);
    let base_name = world
        .title(lead_duchy)
        .map(|d| d.name.clone())
        .unwrap_or_else(|| "Westmarch".to_string());
    let gov = world
        .title(top_id)
        .map(|t| t.government)
        .unwrap_or(GovernmentForm::FeudalMonarchy);
    let raw_vk_name = format_title_name(TitleTier::Kingdom, gov, &base_name);
    let vk_name = ensure_unique_realm_name(world, &raw_vk_name, None);
    let vk_id = TitleId(world.titles.len() as u32);
    let distinct_vk_color =
        pick_distinct_realm_color(world, ((world.titles.len() * 3 + 5) % 24) as u8);

    world.titles.push(Title {
        id: vk_id,
        tier: TitleTier::Kingdom,
        name: vk_name.clone(),
        color_idx: distinct_vk_color,
        holder: Some(recipient),
        de_facto_liege: Some(top_id),
        de_jure_liege: Some(top_id),
        town_id: None,
        capital_town: lead_cap,
        government: gov,
        succession_law: SuccessionLaw::Primogeniture,
        crown_authority: AuthorityLevel::Medium,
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
        legitimacy: 78,
        administrative_decadence: 0,
        regent: None,
        council: CouncilSeats::default(),
        war_directive: WarDirective::Auto,
        created_year: world.clock.year,
        dissolved_year: None,
        founder_name: world.full_name(grantor),
        peak_towns: valid_duchies
            .iter()
            .map(|&d| subordinate_towns(world, d).len() as u16)
            .sum(),
        peak_tier: TitleTier::Kingdom,
        fall_cause: None,
        rally_cooldown_days: 0,
        last_law_change_year: 0,
        threat: 0,
        herd_strength: 0,
        vassal_obedience: 75,
    });

    for &did in &valid_duchies {
        if let Some(dt) = world.title_mut(did) {
            dt.de_jure_liege = Some(vk_id);
        }
        let _ = set_liege(world, did, Some(vk_id));
    }

    if let Some(primary) = primary_title(world, recipient) {
        crate::people::promote_to_ruler_or_noble(
            world,
            recipient,
            SocialRole::Ruler {
                primary_title: primary,
            },
        );
    }
    crate::people::add_opinion_modifier(
        world,
        recipient,
        grantor,
        "Crowned me Vassal King".to_string(),
        55,
        Some(30),
    );
    world.counters.de_jure_vassal_kingdoms_created = world
        .counters
        .de_jure_vassal_kingdoms_created
        .saturating_add(1);

    let tile = lead_cap.and_then(|tid| world.town(tid).map(|t| t.center));
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Politics,
        true,
        format!(
            "{} crowned {} as Vassal King of {}",
            world.full_name(grantor),
            world.full_name(recipient),
            vk_name
        ),
        format!(
            "Delegated {} beneath imperial sovereignty.",
            text::plural(valid_duchies.len(), "duchy", "duchies")
        ),
        lead_cap,
        tile,
        vec![grantor, recipient],
        None,
    );
    Ok(vk_id)
}

/// Picks an unused palette color index (`0..24`) for a newly promoted or created independent realm.
pub fn pick_distinct_realm_color(world: &SimWorld, preferred: u8) -> u8 {
    let mut used = [false; 24];
    for t in &world.titles {
        if t.dissolved_year.is_none() && t.de_facto_liege.is_none() {
            used[(t.color_idx as usize) % 24] = true;
        }
    }
    if !used[(preferred as usize) % 24] {
        return preferred % 24;
    }
    for step in 1..24usize {
        let cand = (preferred as usize + step * 5) % 24;
        if !used[cand] {
            return cand as u8;
        }
    }
    preferred % 24
}

/// Promotes an independent title to `target_tier` (wrapping a Barony in a new Duchy/Kingdom
/// so Barony always remains 1:1 with `town_id`!). Returns the new independent top TitleId.
pub fn promote_realm_to_tier(
    world: &mut SimWorld,
    realm_id: TitleId,
    target_tier: TitleTier,
) -> Result<TitleId, String> {
    let top_id = top_liege(world, realm_id);
    let Some(t) = world.title(top_id).cloned() else {
        return Err("Unknown realm title.".to_string());
    };
    if t.tier >= target_tier {
        return Ok(top_id);
    }
    let cap = realm_capital_town(world, top_id);
    let base_name = cap
        .and_then(|tid| world.town(tid).map(|town| town.name.clone()))
        .unwrap_or_else(|| t.name.clone());

    if t.tier == TitleTier::Barony {
        // Keep Barony intact with its `town_id` and create a higher tier title above it
        let new_id = TitleId(world.titles.len() as u32);
        let raw_name = format_title_name(target_tier, t.government, &base_name);
        let new_name = ensure_unique_realm_name(world, &raw_name, None);
        let distinct_color = pick_distinct_realm_color(world, t.color_idx);
        world.titles.push(Title {
            id: new_id,
            tier: target_tier,
            name: new_name,
            color_idx: distinct_color,
            holder: t.holder,
            de_facto_liege: None,
            de_jure_liege: None,
            town_id: None,
            capital_town: cap,
            government: t.government,
            succession_law: t.succession_law,
            crown_authority: t.crown_authority,
            tax_law: t.tax_law,
            levy_law: t.levy_law,
            religious_policy_zealous: t.religious_policy_zealous,
            vassal_contract: None,
            de_jure_drift: None,
            tenure_years_under_liege: 0,
            crushed_rebellion_until_year: None,
            fealty_sworn_year: None,
            golden_age_years: 0,
            de_jure_cemented: false,
            legitimacy: t.legitimacy.max(70),
            administrative_decadence: t.administrative_decadence,
            regent: t.regent.clone(),
            council: t.council.clone(),
            war_directive: t.war_directive,
            created_year: world.clock.year,
            dissolved_year: None,
            founder_name: t
                .holder
                .map(|h| world.full_name(h))
                .unwrap_or_else(|| t.founder_name.clone()),
            peak_towns: realm_towns(world, top_id).len() as u16,
            peak_tier: target_tier,
            fall_cause: None,
        rally_cooldown_days: 0,
        last_law_change_year: 0,
        threat: 0,
        herd_strength: 0,
        vassal_obedience: 75,
        });
        let _ = set_liege(world, top_id, Some(new_id));
        if let Some(bt) = world.title_mut(top_id) {
            if bt.de_jure_liege.is_none() {
                bt.de_jure_liege = Some(new_id);
            }
            bt.regent = None;
        }
        // Reparent any active war/pact/truce references? Keep wars pointing cleanly at old or update
        remap_top_realm_references(world, top_id, new_id);
        if let Some(h) = t.holder {
            if world.person(h).is_some_and(|p| p.alive && p.age >= 16) {
                crate::people::promote_to_ruler_or_noble(
                    world,
                    h,
                    SocialRole::Ruler {
                        primary_title: new_id,
                    },
                );
            }
        }
        Ok(new_id)
    } else {
        // Duchy -> Kingdom or Kingdom -> Empire upgrades in place cleanly from capital base name!
        let raw_name = format_title_name(target_tier, t.government, &base_name);
        let new_name = ensure_unique_realm_name(world, &raw_name, Some(top_id));
        if let Some(mt) = world.title_mut(top_id) {
            mt.tier = target_tier;
            mt.name = new_name;
            mt.peak_tier = mt.peak_tier.max(target_tier);
            mt.capital_town = cap;
        }
        Ok(top_id)
    }
}

/// Updates active wars, pacts, truces, and factions when a Barony promotes into a higher-tier title.
fn remap_top_realm_references(world: &mut SimWorld, old_top: TitleId, new_top: TitleId) {
    for war in &mut world.active_wars {
        for r in &mut war.attackers {
            if *r == old_top {
                *r = new_top;
            }
        }
        for r in &mut war.defenders {
            if *r == old_top {
                *r = new_top;
            }
        }
        for r in &mut war.allies_atk {
            if *r == old_top {
                *r = new_top;
            }
        }
        for r in &mut war.allies_def {
            if *r == old_top {
                *r = new_top;
            }
        }
        for occ in war.occupied_by.values_mut() {
            if *occ == old_top {
                *occ = new_top;
            }
        }
    }
    for siege in &mut world.sieges {
        if siege.attacker_realm == old_top {
            siege.attacker_realm = new_top;
        }
    }
    for town in &mut world.towns {
        if town.blockaded_by == Some(old_top) {
            town.blockaded_by = Some(new_top);
        }
    }
    for truce in &mut world.truces {
        if truce.realm_a == old_top {
            truce.realm_a = new_top;
        }
        if truce.realm_b == old_top {
            truce.realm_b = new_top;
        }
    }
    for pact in &mut world.pacts {
        if pact.realm_a == old_top {
            pact.realm_a = new_top;
        }
        if pact.realm_b == old_top {
            pact.realm_b = new_top;
        }
    }
    for faction in &mut world.factions {
        if faction.target_realm == old_top {
            faction.target_realm = new_top;
        }
    }
    for army in &mut world.armies {
        if army.realm_id == old_top {
            army.realm_id = new_top;
        }
    }
    for ship in &mut world.ships {
        if ship.realm_id == Some(old_top) {
            ship.realm_id = Some(new_top);
        }
    }
    let old_fealty: Vec<(TownId, u32)> = world
        .town_locks
        .town_fealty_lock_until
        .iter()
        .filter_map(|(&(tid, lid), &u)| if lid == old_top { Some((tid, u)) } else { None })
        .collect();
    for (tid, until) in old_fealty {
        world.town_locks.town_fealty_lock_until.remove(&(tid, old_top));
        world
            .town_locks
            .town_fealty_lock_until
            .entry((tid, new_top))
            .and_modify(|e| *e = (*e).max(until))
            .or_insert(until);
    }
    let old_truces: Vec<(TownId, u32)> = world
        .town_locks
        .town_truce_until
        .iter()
        .filter_map(|(&(tid, lid), &u)| if lid == old_top { Some((tid, u)) } else { None })
        .collect();
    for (tid, until) in old_truces {
        world.town_locks.town_truce_until.remove(&(tid, old_top));
        world
            .town_locks
            .town_truce_until
            .entry((tid, new_top))
            .and_modify(|e| *e = (*e).max(until))
            .or_insert(until);
    }
}

/// Executes a clean Dynastic Personal Union when one ruler inherits or holds two independent Crowns.
/// Strictly preserves ONE primary capital (`dual_capital_rulers == 0`, `headless_realms == 0`).
pub fn execute_personal_union(
    world: &mut SimWorld,
    ruler: PersonId,
    crown_a: TitleId,
    crown_b: TitleId,
) {
    if crown_a == crown_b {
        return;
    }
    let (Some(ta), Some(tb)) = (world.title(crown_a).cloned(), world.title(crown_b).cloned()) else {
        return;
    };
    if ta.dissolved_year.is_some() || tb.dissolved_year.is_some() {
        return;
    }

    // Pick senior crown (higher tier, then more living towns, then lower ID)
    let towns_a = realm_towns(world, crown_a).len();
    let towns_b = realm_towns(world, crown_b).len();
    let (senior_id, junior_id) = if (ta.tier, towns_a, std::cmp::Reverse(crown_a.0))
        >= (tb.tier, towns_b, std::cmp::Reverse(crown_b.0))
    {
        (crown_a, crown_b)
    } else {
        (crown_b, crown_a)
    };

    let senior_tier = world.title(senior_id).map(|t| t.tier).unwrap_or(TitleTier::Barony);
    let junior_tier = world.title(junior_id).map(|t| t.tier).unwrap_or(TitleTier::Barony);
    let senior_name = world.title(senior_id).map(|t| t.name.clone()).unwrap_or_default();
    let junior_name = world.title(junior_id).map(|t| t.name.clone()).unwrap_or_default();

    let final_senior = if senior_tier > junior_tier {
        let _ = set_liege(world, junior_id, Some(senior_id));
        remap_top_realm_references(world, junior_id, senior_id);
        senior_id
    } else {
        match senior_tier {
            TitleTier::Barony => {
                // Two Baronies united -> elevate into one Duchy with senior's town as sole primary capital
                if let Ok(duchy_id) = promote_realm_to_tier(world, senior_id, TitleTier::Duchy) {
                    let _ = set_liege(world, junior_id, Some(duchy_id));
                    remap_top_realm_references(world, junior_id, duchy_id);
                    duchy_id
                } else {
                    senior_id
                }
            }
            TitleTier::Duchy => {
                // Two Duchies united -> create/promote into one Kingdom
                if let Ok(kingdom_id) = promote_realm_to_tier(world, senior_id, TitleTier::Kingdom) {
                    let _ = set_liege(world, junior_id, Some(kingdom_id));
                    remap_top_realm_references(world, junior_id, kingdom_id);
                    kingdom_id
                } else {
                    senior_id
                }
            }
            TitleTier::Kingdom => {
                // Two Kingdoms united: if combined >= 5 towns, promote to Empire and keep junior as subordinate;
                // otherwise fold junior's direct children into senior Kingdom and dissolve junior cleanly.
                let combined_towns = towns_a + towns_b;
                if combined_towns >= EMPIRE_CEMENT_MIN_TOWNS {
                    if let Ok(emp_id) = promote_realm_to_tier(world, senior_id, TitleTier::Empire) {
                        let _ = set_liege(world, junior_id, Some(emp_id));
                        remap_top_realm_references(world, junior_id, emp_id);
                        emp_id
                    } else {
                        absorb_and_dissolve_junior(world, senior_id, junior_id);
                        senior_id
                    }
                } else {
                    absorb_and_dissolve_junior(world, senior_id, junior_id);
                    senior_id
                }
            }
            TitleTier::Empire => {
                // Two Empires united -> fold junior's children into senior Empire and dissolve junior
                absorb_and_dissolve_junior(world, senior_id, junior_id);
                senior_id
            }
        }
    };

    // Cancel any war between the newly united crowns
    for war in &mut world.active_wars {
        if war.is_opposing(senior_id, junior_id) || war.is_opposing(final_senior, junior_id) {
            war.outcome = Some(crate::types::WarOutcome::Invalidated);
        }
    }

    world.counters.personal_unions_formed =
        world.counters.personal_unions_formed.saturating_add(1);
    ensure_ruler_residency(world, ruler, final_senior);
    let cap = realm_capital_town(world, final_senior);
    let tile = cap.and_then(|tid| world.town(tid).map(|t| t.center));
    let ruler_name = world.full_name(ruler);
    let united_name = world
        .title(final_senior)
        .map(|t| t.name.clone())
        .unwrap_or(senior_name.clone());
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Dynasty,
        true,
        format!(
            "United Crowns: {} united {} and {} under {}",
            ruler_name, senior_name, junior_name, united_name
        ),
        "Dynastic Personal Union merged two crowns under a single sovereign capital.".to_string(),
        cap,
        tile,
        vec![ruler],
        None,
    );
}

fn absorb_and_dissolve_junior(world: &mut SimWorld, senior_id: TitleId, junior_id: TitleId) {
    let children: Vec<TitleId> = world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none() && t.de_facto_liege == Some(junior_id))
        .map(|t| t.id)
        .collect();
    for cid in children {
        let _ = set_liege(world, cid, Some(senior_id));
    }
    remap_top_realm_references(world, junior_id, senior_id);
    let year = world.clock.year;
    if let Some(jt) = world.title_mut(junior_id) {
        jt.dissolved_year = Some(year);
        jt.de_facto_liege = None;
        jt.vassal_contract = None;
        jt.fall_cause = Some("Merged in Personal Union".to_string());
    }
}

// ============================================================================
// Succession Laws (Primogeniture, Partition, Feudal Elective, Tanistry)
// ============================================================================

/// Selects the canonical living heir for `title_id` according to its `SuccessionLaw`.
pub fn choose_heir(
    world: &SimWorld,
    title_id: TitleId,
    excluding: Option<PersonId>,
) -> Option<PersonId> {
    let t = world.title(title_id)?;
    let holder_id = t.holder;
    let cap_opt = t.capital_town.or(t.town_id);
    // Strict disqualification of traitors, realm prisoners, and capital exiles (`traitor_remains_heir == 0`)
    let is_ok = |pid: PersonId| -> bool {
        excluding != Some(pid)
            && world.person(pid).is_some_and(|p| {
                p.alive
                    && !p.traitor_revocation_cause
                    && !matches!(
                        p.activity,
                        ActivityMode::Imprisoned { captor_realm, .. } if captor_realm == title_id
                    )
                    && !(cap_opt.is_some() && p.exiled_from == cap_opt)
            })
    };

    match t.succession_law {
        SuccessionLaw::Primogeniture | SuccessionLaw::Partition => {
            if let Some(hid) = holder_id {
                if let Some(hp) = world.person(hid) {
                    // 1. Eldest living legitimate child
                    let mut children: Vec<PersonId> = hp
                        .children
                        .iter()
                        .copied()
                        .filter(|&c| {
                            is_ok(c) && world.person(c).is_some_and(|cp| !cp.is_bastard)
                        })
                        .collect();
                    children.sort_by_key(|&c| {
                        let age = world.person(c).map(|p| p.age).unwrap_or(0);
                        (std::cmp::Reverse(age), c.0)
                    });
                    if let Some(&first) = children.first() {
                        return Some(first);
                    }
                    // 2. Eldest living grandchild
                    for &c in &hp.children {
                        if let Some(cp) = world.person(c) {
                            let mut gcs: Vec<PersonId> = cp
                                .children
                                .iter()
                                .copied()
                                .filter(|&gc| is_ok(gc))
                                .collect();
                            gcs.sort_by_key(|&gc| {
                                (
                                    std::cmp::Reverse(
                                        world.person(gc).map(|p| p.age).unwrap_or(0),
                                    ),
                                    gc.0,
                                )
                            });
                            if let Some(&first_gc) = gcs.first() {
                                return Some(first_gc);
                            }
                        }
                    }
                    // 3. Living sibling (shares father or mother)
                    let mut siblings: Vec<PersonId> = world
                        .people
                        .iter()
                        .filter(|p| {
                            is_ok(p.id)
                                && p.id != hid
                                && ((hp.father.is_some() && p.father == hp.father)
                                    || (hp.mother.is_some() && p.mother == hp.mother))
                        })
                        .map(|p| p.id)
                        .collect();
                    siblings.sort_by_key(|&s| {
                        (
                            std::cmp::Reverse(world.person(s).map(|p| p.age).unwrap_or(0)),
                            s.0,
                        )
                    });
                    if let Some(&sib) = siblings.first() {
                        return Some(sib);
                    }
                    // 4. Living member of the same House (adult preferred)
                    let mut house_members: Vec<PersonId> = world
                        .people
                        .iter()
                        .filter(|p| is_ok(p.id) && p.house_id == hp.house_id)
                        .map(|p| p.id)
                        .collect();
                    house_members.sort_by_key(|&m| {
                        let p = world.person(m).unwrap();
                        (
                            std::cmp::Reverse(p.age >= 16),
                            std::cmp::Reverse(p.prestige),
                            std::cmp::Reverse(p.age),
                            m.0,
                        )
                    });
                    if let Some(&hm) = house_members.first() {
                        return Some(hm);
                    }
                }
            }
        }
        SuccessionLaw::FeudalElective => {
            // PeasantCommune elects its Tribune from living adult Commoners in the realm!
            if t.government == GovernmentForm::PeasantCommune {
                let mut commoner_candidates = BTreeSet::new();
                for tid in subordinate_towns(world, title_id) {
                    if let Some(tw) = world.town(tid) {
                        for &pid in &tw.residents {
                            if is_ok(pid)
                                && world.person(pid).is_some_and(|p| {
                                    p.age >= 18
                                        && matches!(p.role, SocialRole::Commoner { .. })
                                        && !matches!(
                                            p.activity,
                                            ActivityMode::Imprisoned { .. }
                                                | ActivityMode::WildernessExile { .. }
                                        )
                                })
                            {
                                commoner_candidates.insert(pid);
                            }
                        }
                    }
                }
                if let Some(best) = commoner_candidates.into_iter().max_by_key(|&cid| {
                    let p = world.person(cid).unwrap();
                    let score = (p.skills.leadership as i32) * 2
                        + (p.skills.diplomacy as i32) * 2
                        + (p.skills.farming as i32)
                        + (p.prestige / 15)
                        + if p.traits.contains(&Trait::Just) { 18 } else { 0 };
                    (score, std::cmp::Reverse(cid.0))
                }) {
                    return Some(best);
                }
            }

            // Vassals & councillors elect best adult candidate among dynasty + vassals + councillors
            let mut candidates = BTreeSet::new();
            if let Some(hid) = holder_id {
                if let Some(hp) = world.person(hid) {
                    for &c in &hp.children {
                        if is_ok(c) && world.person(c).is_some_and(|p| p.age >= 16) {
                            candidates.insert(c);
                        }
                    }
                    for p in &world.people {
                        if is_ok(p.id) && p.house_id == hp.house_id && p.age >= 16 {
                            candidates.insert(p.id);
                        }
                    }
                }
            }
            for vt in direct_vassal_titles(world, title_id) {
                if let Some(vh) = world.title(vt).and_then(|x| x.holder) {
                    if is_ok(vh) && world.person(vh).is_some_and(|p| p.age >= 16) {
                        candidates.insert(vh);
                    }
                }
            }
            for seat in crate::types::CouncilSeat::ALL {
                if let Some(ch) = t.council.get(seat) {
                    if is_ok(ch) && world.person(ch).is_some_and(|p| p.age >= 16) {
                        candidates.insert(ch);
                    }
                }
            }
            if let Some(best) = candidates.into_iter().max_by_key(|&cid| {
                let p = world.person(cid).unwrap();
                let score = (p.skills.diplomacy as i32) * 2
                    + (p.skills.leadership as i32) * 2
                    + (p.prestige / 15)
                    + if p.traits.contains(&Trait::Just) { 15 } else { 0 };
                (score, std::cmp::Reverse(cid.0))
            }) {
                return Some(best);
            }
        }
        SuccessionLaw::Tanistry => {
            if let Some(hid) = holder_id {
                if let Some(hp) = world.person(hid) {
                    if let Some(best) = world
                        .people
                        .iter()
                        .filter(|p| is_ok(p.id) && p.house_id == hp.house_id && p.age >= 18)
                        .max_by_key(|p| {
                            let score = (p.skills.leadership as i32) * 2
                                + (p.skills.combat as i32)
                                + (p.skills.diplomacy as i32)
                                + (p.age as i32) / 2;
                            (score, std::cmp::Reverse(p.id.0))
                        })
                        .map(|p| p.id)
                    {
                        return Some(best);
                    }
                }
            }
        }
    }

    // Fallback: living spouse, councillor, or notable adult resident of capital / realm towns
    if let Some(hid) = holder_id {
        if let Some(sp) = world.person(hid).and_then(|p| p.spouse) {
            if is_ok(sp) && world.person(sp).is_some_and(|p| p.age >= 16) {
                return Some(sp);
            }
        }
    }
    for seat in crate::types::CouncilSeat::ALL {
        if let Some(ch) = t.council.get(seat) {
            if is_ok(ch) && world.person(ch).is_some_and(|p| p.age >= 16) {
                return Some(ch);
            }
        }
    }
    let towns = subordinate_towns(world, title_id);
    let mut best_resident: Option<PersonId> = None;
    let mut best_score = i32::MIN;
    for tid in towns {
        if let Some(town) = world.town(tid) {
            for &pid in &town.residents {
                if !is_ok(pid) {
                    continue;
                }
                let Some(p) = world.person(pid) else {
                    continue;
                };
                if matches!(p.activity, ActivityMode::Imprisoned { .. } | ActivityMode::WildernessExile { .. }) {
                    continue;
                }
                let adult_bonus = if p.age >= 16 { 1000 } else { 0 };
                let score = adult_bonus
                    + (p.skills.leadership as i32) * 3
                    + (p.skills.diplomacy as i32) * 2
                    + p.prestige;
                if score > best_score {
                    best_score = score;
                    best_resident = Some(pid);
                }
            }
        }
    }
    if best_resident.is_some() {
        return best_resident;
    }

    // Last-resort fallback: any living adult in the world so `headless_realms == 0` NEVER fails
    world
        .people
        .iter()
        .filter(|p| is_ok(p.id))
        .max_by_key(|p| (p.age >= 16, p.skills.leadership, std::cmp::Reverse(p.id.0)))
        .map(|p| p.id)
}

/// Death-triggered succession hook (alias for `handle_title_succession`).
pub fn on_holder_died(world: &mut SimWorld, deceased_id: PersonId) {
    handle_title_succession(world, deceased_id);
}

/// Executes full feudal succession for all active titles held by `deceased_id`.
/// Resets vassal Tenure Loyalty immediately, applies Partition/Elective/Tanistry/Primogeniture,
/// grants dynastic Claims to secondary children, and cleanly executes death-triggered Personal Unions
/// (with optional Succession Wars when contested by rival crowns).
pub fn handle_title_succession(world: &mut SimWorld, deceased_id: PersonId) {
    let mut held_titles: Vec<TitleId> = world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none() && t.holder == Some(deceased_id))
        .map(|t| t.id)
        .collect();
    if held_titles.is_empty() {
        return;
    }
    held_titles.sort_by_key(|&tid| {
        let tier = world.title(tid).map(|t| t.tier).unwrap_or(TitleTier::Barony);
        (std::cmp::Reverse(tier), tid.0)
    });

    // Immediately reset Tenure Loyalty (+10) on every vassal of the deceased monarch
    // and apply -55% succession dread shock across the deceased ruler's towns!
    for t in &mut world.titles {
        if t.dissolved_year.is_none() {
            if let Some(liege) = t.de_facto_liege {
                if held_titles.contains(&liege) {
                    t.tenure_years_under_liege = 0;
                }
            }
        }
    }
    apply_succession_dread_shock(world, held_titles[0]);

    let primary_id = held_titles[0];
    let law = world
        .title(primary_id)
        .map(|t| t.succession_law)
        .unwrap_or(SuccessionLaw::Primogeniture);
    let primary_cap = realm_capital_town(world, primary_id);

    // Living legitimate children for Partition & dynastic claims
    let mut living_children: Vec<PersonId> = world
        .person(deceased_id)
        .map(|p| {
            p.children
                .iter()
                .copied()
                .filter(|&c| {
                    c != deceased_id
                        && world.person(c).is_some_and(|cp| cp.alive && !cp.is_bastard)
                })
                .collect()
        })
        .unwrap_or_default();
    living_children.sort_by_key(|&c| {
        (
            std::cmp::Reverse(world.person(c).map(|p| p.age).unwrap_or(0)),
            c.0,
        )
    });

    // Death-triggered Personal Union check: if the deceased died childless on an independent crown
    // and their spouse or a close house-kin wears another independent crown, prefer that sovereign as heir!
    let primary_is_indep = world
        .title(primary_id)
        .is_some_and(|t| t.de_facto_liege.is_none());
    let mut primary_heir = match choose_heir(world, primary_id, Some(deceased_id)) {
        Some(h) => h,
        None => return,
    };
    if living_children.is_empty()
        && primary_is_indep
        && matches!(law, SuccessionLaw::Primogeniture | SuccessionLaw::Partition)
    {
        let pu_candidate: Option<PersonId> = world.person(deceased_id).and_then(|dp| {
            let spouse_crown = dp.spouse.filter(|&sp| {
                sp != deceased_id
                    && world.person(sp).is_some_and(|p| {
                        p.alive && p.age >= 16 && !crate::people::is_imprisoned(world, sp)
                    })
                    && primary_title(world, sp).is_some_and(|pt| {
                        let top = top_liege(world, pt);
                        !held_titles.contains(&top)
                            && world.title(top).is_some_and(|t| {
                                t.dissolved_year.is_none()
                                    && t.de_facto_liege.is_none()
                                    && t.holder == Some(sp)
                            })
                    })
            });
            if spouse_crown.is_some() {
                return spouse_crown;
            }
            // Otherwise check if a sibling or same-house sovereign wears another independent crown
            let d_house = dp.house_id;
            world.titles.iter().find_map(|t| {
                if t.dissolved_year.is_some()
                    || t.de_facto_liege.is_some()
                    || held_titles.contains(&t.id)
                {
                    return None;
                }
                let h = t.holder?;
                if h == deceased_id {
                    return None;
                }
                let hp = world.person(h)?;
                if hp.alive
                    && hp.age >= 16
                    && hp.house_id == d_house
                    && !hp.traitor_revocation_cause
                    && !crate::people::is_imprisoned(world, h)
                {
                    Some(h)
                } else {
                    None
                }
            })
        });
        if let Some(pu_heir) = pu_candidate {
            primary_heir = pu_heir;
        }
    }

    let secondary_children: Vec<PersonId> = living_children
        .iter()
        .copied()
        .filter(|&c| c != primary_heir)
        .collect();

    // Check if primary_heir ALREADY holds another independent crown before succession
    let existing_heir_independent: Option<TitleId> = primary_title(world, primary_heir)
        .map(|pt| top_liege(world, pt))
        .filter(|&top| {
            !held_titles.contains(&top)
                && world.title(top).is_some_and(|t| {
                    t.dissolved_year.is_none()
                        && t.de_facto_liege.is_none()
                        && t.holder == Some(primary_heir)
                })
        });

    // Distribute titles according to SuccessionLaw
    let primary_tier = world
        .title(primary_id)
        .map(|t| t.tier)
        .unwrap_or(TitleTier::Barony);
    let mut sec_idx = 0usize;

    for (idx, &tid) in held_titles.iter().enumerate() {
        let is_cap_barony = world
            .title(tid)
            .is_some_and(|t| t.town_id.is_some() && t.town_id == primary_cap);
        let recipient = if idx == 0 || is_cap_barony || law != SuccessionLaw::Partition {
            primary_heir
        } else if !secondary_children.is_empty() && primary_tier > TitleTier::Barony {
            let child = secondary_children[sec_idx % secondary_children.len()];
            sec_idx += 1;
            child
        } else {
            primary_heir
        };
        let _ = grant_title(world, tid, recipient);
    }

    // Secondary children receive dynastic Claims on the primary title (fuel for Claimant Factions!)
    let year = world.clock.year;
    for &sc in &secondary_children {
        if let Some(p) = world.person_mut(sc) {
            if !p.claims.iter().any(|c| c.title_id == primary_id) {
                p.claims.push(TitleClaim {
                    title_id: primary_id,
                    strong: false,
                    acquired_year: year,
                });
            }
        }
    }

    // If primary_heir now holds two independent crowns, cleanly execute Personal Union
    // and check for a contested Succession War from rival sovereigns!
    if let Some(other_crown) = existing_heir_independent {
        let new_top = top_liege(world, primary_id);
        if new_top != other_crown
            && world.title(new_top).and_then(|t| t.holder) == Some(primary_heir)
            && world.title(other_crown).and_then(|t| t.holder) == Some(primary_heir)
        {
            execute_personal_union(world, primary_heir, other_crown, new_top);
            let united_top = top_liege(world, other_crown);
            let united_cap = realm_capital_town(world, united_top);
            // Possible Succession War: a rival neighboring independent sovereign contests the Personal Union!
            if let Some(u_cap) = united_cap {
                let rival_contestant: Option<(TitleId, PersonId)> = world
                    .titles
                    .iter()
                    .filter(|t| {
                        t.dissolved_year.is_none()
                            && t.de_facto_liege.is_none()
                            && t.id != united_top
                            && t.tier >= TitleTier::Duchy
                    })
                    .filter_map(|t| {
                        let rh = t.holder?;
                        if rh == primary_heir || world.inhabited_person == Some(rh) {
                            return None;
                        }
                        let rcap = realm_capital_town(world, t.id)?;
                        if !crate::diplomacy::can_towns_interact(world, rcap, u_cap, false, true) {
                            return None;
                        }
                        let op = crate::people::compute_opinion_breakdown(world, rh, primary_heir).total;
                        let has_claim = world
                            .person(rh)
                            .is_some_and(|p| p.claims.iter().any(|c| c.title_id == primary_id));
                        if (has_claim || op <= -15)
                            && crate::war::can_start_or_join_war(
                                world,
                                t.id,
                                united_top,
                                crate::types::WarType::Claimant,
                            )
                            .is_ok()
                        {
                            Some((t.id, rh))
                        } else {
                            None
                        }
                    })
                    .next();
                if let Some((rival_realm, rival_holder)) = rival_contestant {
                    if world.rng.chance_pct(45) {
                        let _ = crate::war::declare_war(
                            world,
                            rival_realm,
                            united_top,
                            crate::types::WarType::Claimant,
                            Some(u_cap),
                            Some(rival_holder),
                        );
                    }
                }
            }
        }
    }

    // Guarantee primary_heir resides inside their newly inherited realm
    if let Some(pt) = primary_title(world, primary_heir) {
        ensure_ruler_residency(world, primary_heir, pt);
    }

    // Exclave Independence on Succession: disconnected exclave vassals may break free cleanly
    // when a sovereign Kingdom/Empire changes hands (if not fealty-locked or at war).
    if primary_is_indep && primary_tier >= TitleTier::Kingdom {
        let top_after = top_liege(world, primary_id);
        let at_war = world.active_wars.iter().any(|w| w.involves(top_after));
        if !at_war {
            let exclave_vassals: Vec<(TitleId, TownId)> = realm_vassal_titles(world, top_after)
                .into_iter()
                .filter_map(|vt| {
                    let t = world.title(vt)?;
                    if t.holder == Some(primary_heir) {
                        return None;
                    }
                    let tid = t.town_id.or(t.capital_town)?;
                    let is_exc = world.town(tid).is_some_and(|tw| tw.alive && tw.is_exclave);
                    if is_exc
                        && world
                            .town_locks
                            .can_town_secede_or_rebel(tid, top_after, year, false)
                            .is_ok()
                    {
                        Some((vt, tid))
                    } else {
                        None
                    }
                })
                .collect();
            for (vt, tid) in exclave_vassals {
                if set_liege(world, vt, None).is_ok() {
                    if let Some(tw) = world.town_mut(tid) {
                        tw.is_exclave = false;
                    }
                    let vname = world.title(vt).map(|t| t.name.clone()).unwrap_or_default();
                    let tname = world.town(tid).map(|t| t.name.clone()).unwrap_or_default();
                    let ttile = world.town(tid).map(|t| t.center);
                    crate::chronicle::log_chronicle(
                        world,
                        ChronicleCategory::Politics,
                        false,
                        format!("Exclave {} broke away from {} on succession", vname, tname),
                        "A distant exclave asserted independence during the royal succession."
                            .to_string(),
                        Some(tid),
                        ttile,
                        world.title(vt).and_then(|t| t.holder).into_iter().collect(),
                        None,
                    );
                }
            }
        }
    }

    // Ensure child regency if heir is under 16
    if world.person(primary_heir).is_some_and(|p| p.age < 16) {
        ensure_regent_for_title(world, primary_id);
    }

    let primary_name = world
        .title(primary_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| "the realm".to_string());
    let heir_name = world.full_name(primary_heir);
    let deceased_name = world.full_name(deceased_id);
    let tile = primary_cap.and_then(|tid| world.town(tid).map(|t| t.center));
    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Dynasty,
        primary_tier >= TitleTier::Kingdom,
        format!(
            "{} inherited {} following the death of {}",
            heir_name, primary_name, deceased_name
        ),
        format!("Succession carried out under {} law.", law.label()),
        primary_cap,
        tile,
        vec![primary_heir, deceased_id],
        None,
    );

    reconcile_all_titles(world);
}

/// Appoints a living adult Regent for a child-ruled title (`holder.age < 16`).
pub fn ensure_regent_for_title(world: &mut SimWorld, title_id: TitleId) {
    let Some((holder_id, already_valid)) = world.title(title_id).map(|t| {
        let valid = t.regent.as_ref().is_some_and(|r| {
            world
                .person(r.regent_id)
                .is_some_and(|p| p.alive && p.age >= 16 && !crate::people::is_imprisoned(world, p.id))
        });
        (t.holder, valid)
    }) else {
        return;
    };
    let Some(hid) = holder_id else {
        return;
    };
    let needs_regent = world
        .person(hid)
        .is_some_and(|p| p.alive && (p.age < 16 || crate::people::is_imprisoned(world, hid)));
    if !needs_regent {
        if let Some(t) = world.title_mut(title_id) {
            t.regent = None;
        }
        return;
    }
    if already_valid {
        return;
    }
    if let Some(t) = world.title_mut(title_id) {
        t.regent = None;
    }

    // Pick best adult Regent: surviving parent -> councillor -> adult relative -> capital notable
    let mut candidate: Option<PersonId> = None;
    if let Some(hp) = world.person(hid) {
        for pid in [hp.mother, hp.father].into_iter().flatten() {
            if world
                .person(pid)
                .is_some_and(|p| p.alive && p.age >= 16 && !crate::people::is_imprisoned(world, pid))
            {
                candidate = Some(pid);
                break;
            }
        }
    }
    if candidate.is_none() {
        if let Some(t) = world.title(title_id) {
            for seat in crate::types::CouncilSeat::ALL {
                if let Some(cid) = t.council.get(seat) {
                    if cid != hid
                        && world.person(cid).is_some_and(|p| {
                            p.alive && p.age >= 16 && !crate::people::is_imprisoned(world, cid)
                        })
                    {
                        candidate = Some(cid);
                        break;
                    }
                }
            }
        }
    }
    if candidate.is_none() {
        if let Some(cap) = realm_capital_town(world, title_id) {
            if let Some(town) = world.town(cap) {
                candidate = town
                    .residents
                    .iter()
                    .copied()
                    .filter(|&pid| {
                        pid != hid
                            && world.person(pid).is_some_and(|p| {
                                p.alive && p.age >= 16 && !crate::people::is_imprisoned(world, pid)
                            })
                    })
                    .max_by_key(|&pid| {
                        let p = world.person(pid).unwrap();
                        (p.skills.diplomacy as i32 + p.skills.leadership as i32, std::cmp::Reverse(pid.0))
                    });
            }
        }
    }

    if let Some(regent_id) = candidate {
        if let Some(t) = world.title_mut(title_id) {
            t.regent = Some(RegencyState {
                regent_id,
                entrenchment: 10,
                embezzled_gold: 0,
            });
        }
        // Regents govern via `title.regent` without duplicating `SocialRole::Ruler { primary_title }`,
        // while staying strictly exempt from menial/tenant labor!
        if primary_title(world, regent_id).is_none() {
            ensure_regent_non_conflicting_role(world, regent_id, title_id);
        }
    }
}

/// Assigns an unlanded Regent a non-conflicting menial-exempt social role (`Clergy` or `LandedNoble`)
/// so `duplicate_title_rulers == 0` AND `ruler_or_priest_doing_tenant_labor == 0` always hold.
fn ensure_regent_non_conflicting_role(
    world: &mut SimWorld,
    regent_id: PersonId,
    title_id: TitleId,
) {
    let Some((cur_role, house, faith_opt)) = world
        .person(regent_id)
        .map(|p| (p.role, p.house_id, p.faith_id))
    else {
        return;
    };
    let title_gov = world.title(title_id).map(|t| t.government);
    let desired = match cur_role {
        SocialRole::Clergy { .. } | SocialRole::LandedNoble { .. } => cur_role,
        _ if title_gov == Some(GovernmentForm::Theocracy) && faith_opt.is_some() => {
            SocialRole::Clergy {
                faith: faith_opt.unwrap(),
                is_head: false,
            }
        }
        _ => SocialRole::LandedNoble { house },
    };
    crate::people::promote_to_ruler_or_noble(world, regent_id, desired);
}

// ============================================================================
// Graph Reconciliation & Annual Feudal Maintenance
// ============================================================================

/// Ensures a single title's `vassal_contract` and `de_facto_liege` obey Crown Domain exclusivity.
fn sync_title_contract_and_parent(world: &mut SimWorld, title_id: TitleId) {
    let top_id = top_liege(world, title_id);
    let top_holder = world.title(top_id).and_then(|t| t.holder);
    let top_tier = world.title(top_id).map(|t| t.tier).unwrap_or(TitleTier::Barony);

    let (holder, liege, tier, dissolved) = match world.title(title_id) {
        Some(t) => (t.holder, t.de_facto_liege, t.tier, t.dissolved_year.is_some()),
        None => return,
    };
    if dissolved {
        if let Some(t) = world.title_mut(title_id) {
            t.de_facto_liege = None;
            t.vassal_contract = None;
        }
        return;
    }

    if title_id == top_id {
        let had_stale_liege = liege.is_some();
        if let Some(t) = world.title_mut(title_id) {
            t.de_facto_liege = None;
            t.vassal_contract = None;
        }
        if had_stale_liege {
            for tid in subordinate_towns(world, title_id) {
                world.town_locks.crushed_rebellion_until.remove(&tid);
            }
        }
        return;
    }

    let parent_holder = liege.and_then(|l| world.title(l)).and_then(|t| t.holder);
    let is_crown_dom = holder.is_some() && holder == top_holder;
    let same_as_direct_liege = holder.is_some() && holder == parent_holder;
    if is_crown_dom {
        // Crown Domain MUST NOT sit beneath an intermediate title held by a different person!
        if parent_holder != top_holder && top_tier > tier {
            if let Some(t) = world.title_mut(title_id) {
                t.de_facto_liege = Some(top_id);
            }
        }
        if let Some(t) = world.title_mut(title_id) {
            t.vassal_contract = None;
        }
        for f in &mut world.factions {
            f.member_titles.remove(&title_id);
        }
    } else if same_as_direct_liege {
        // Subordinate title directly held by its immediate liege (e.g., Vassal Duke's own Barony):
        // never carries a self-vassal contract!
        if let Some(t) = world.title_mut(title_id) {
            t.vassal_contract = None;
        }
    } else if let Some(t) = world.title_mut(title_id) {
        if t.vassal_contract.is_none() {
            t.vassal_contract = Some(FeudalContract::default());
        }
    }
}

/// Cleanly dissolves a title whose last town fell to ruin, preserving a strong `TitleClaim`
/// and `"Lost Home"` memory on any displaced living holder, scrubbing stale factions/wars,
/// and ensuring zero orphaned/headless titles or usurped host towns.
pub fn dissolve_ruined_title_cleanly(
    world: &mut SimWorld,
    title_id: TitleId,
    cause: &str,
) {
    let year = world.clock.year;
    let Some((already_dissolved, prev_holder, title_name)) = world
        .title(title_id)
        .map(|t| (t.dissolved_year.is_some(), t.holder, t.name.clone()))
    else {
        return;
    };
    if already_dissolved {
        return;
    }

    // 1. Dissolve title & clear liege/contract/regency
    if let Some(t) = world.title_mut(title_id) {
        t.dissolved_year = Some(year);
        t.de_facto_liege = None;
        t.vassal_contract = None;
        t.regent = None;
        if t.fall_cause.is_none() {
            t.fall_cause = Some(cause.to_string());
        }
    }

    // 2. Scrub any active factions targeting or containing this dissolved title
    for f in &mut world.factions {
        if !f.active {
            continue;
        }
        if f.target_realm == title_id {
            f.active = false;
            f.member_titles.clear();
        } else if f.member_titles.remove(&title_id) && f.member_titles.is_empty() {
            f.active = false;
        }
    }

    // 3. Invalidate any active wars where this dissolved title was a sole belligerent
    for war in &mut world.active_wars {
        war.attackers.retain(|&id| id != title_id);
        war.defenders.retain(|&id| id != title_id);
        if war.attackers.is_empty() || war.defenders.is_empty() {
            war.outcome = Some(crate::types::WarOutcome::Invalidated);
        }
    }

    // 3b. Disband any active armies belonging to this dissolved title (`fracture_orphaned_vassal_or_army == 0`)
    let orphaned_armies: Vec<crate::id::ArmyId> = world
        .armies
        .iter()
        .filter(|a| a.active && a.realm_id == title_id)
        .map(|a| a.id)
        .collect();
    for aid in orphaned_armies {
        crate::war::disband_army(world, aid);
    }

    // 4. Preserve strong TitleClaim & "Lost Home" memory on displaced living holder,
    //    and either relocate them to a remaining ruled title or demote cleanly without usurping host towns.
    if let Some(holder_id) = prev_holder {
        if world.person(holder_id).is_some_and(|p| p.alive) {
            if let Some(p) = world.person_mut(holder_id) {
                if !p.claims.iter().any(|c| c.title_id == title_id) {
                    p.claims.push(TitleClaim {
                        title_id,
                        strong: true,
                        acquired_year: year,
                    });
                }
                crate::narrative_db::push_notable_memory(
                    p.memory_bank.get_or_insert_with(Default::default),
                    crate::types::TimedMemory {
                        year,
                        group: crate::types::MemoryGroup::Personal,
                        weight: 90,
                        tag: "Lost Home".to_string(),
                        text: format!("Lost {} when its last settlement fell ({}).", title_name, cause),
                    },
                );
            }
            crate::people::add_memory_dedup(
                world,
                holder_id,
                format!("lost_title_{}_{}", title_id.0, year),
                format!("Displaced from {} ({})", title_name, cause),
                None,
            );

            if let Some(remaining_primary) = primary_title(world, holder_id) {
                if world.person(holder_id).is_some_and(|p| p.alive && p.age >= 16) {
                    crate::people::promote_to_ruler_or_noble(
                        world,
                        holder_id,
                        SocialRole::Ruler {
                            primary_title: remaining_primary,
                        },
                    );
                }
                ensure_ruler_residency(world, holder_id, remaining_primary);
            } else {
                // Lost their LAST town: demote cleanly (LandedNoble ONLY if owning property in a living town, else ImpoverishedGentry)
                let owns_living_prop = world.person(holder_id).is_some_and(|p| {
                    p.owned_properties.iter().any(|&prid| {
                        world.properties.get(prid.index()).is_some_and(|pr| {
                            world.town(pr.town_id).is_some_and(|tw| tw.alive)
                        })
                    })
                });
                if let Some(p) = world.person_mut(holder_id) {
                    if matches!(p.role, SocialRole::Ruler { .. }) {
                        let house = p.house_id;
                        p.role = if owns_living_prop {
                            SocialRole::LandedNoble { house }
                        } else {
                            SocialRole::ImpoverishedGentry { house }
                        };
                    }
                }
            }
        }
    }
}

/// Reconciles all feudal titles, holders, liege links, Personal Unions, Regencies, and
/// ruler social roles so zero graph contradictions can ever exist.
pub fn reconcile_all_titles(world: &mut SimWorld) {
    let year = world.clock.year;
    world.town_locks.prune_expired(year);
    let title_count = world.titles.len();

    // 1. Dissolve baronies of dead towns cleanly (preserving claims & memories) and sanitize title names
    for idx in 0..title_count {
        let (tid_opt, tier, gov, name) = {
            let t = &world.titles[idx];
            (t.town_id, t.tier, t.government, t.name.clone())
        };
        if let Some(town_id) = tid_opt {
            if !world.town(town_id).is_some_and(|town| town.alive) {
                let title_id = TitleId(idx as u32);
                dissolve_ruined_title_cleanly(world, title_id, "Last town fell to ruin");
                continue;
            }
        }
        let title_id = TitleId(idx as u32);
        let is_dup = world.titles[idx].dissolved_year.is_none()
            && world.titles.iter().take(idx).any(|prev| {
                prev.dissolved_year.is_none() && prev.name.eq_ignore_ascii_case(&name)
            });
        if name.trim().is_empty()
            || name.to_ascii_lowercase().contains("nameless")
            || name.contains(" (")
            || (tier == TitleTier::Empire && name.contains("Kingdom of "))
            || is_dup
        {
            let cap_base = realm_capital_town(world, title_id)
                .or(tid_opt)
                .and_then(|tid| world.town(tid).map(|town| town.name.clone()))
                .unwrap_or_else(|| format!("Realm{}", idx + 1));
            let raw = format_title_name(tier, gov, &cap_base);
            world.titles[idx].name = ensure_unique_realm_name(world, &raw, Some(title_id));
        }
    }

    // 2. Break any self-vassal, cycle, dissolved-parent, or invalid-tier liege links
    for idx in 0..title_count {
        let tid = TitleId(idx as u32);
        let (dissolved, my_tier, liege_opt) = {
            let t = &world.titles[idx];
            (t.dissolved_year.is_some(), t.tier, t.de_facto_liege)
        };
        if dissolved {
            world.titles[idx].de_facto_liege = None;
            world.titles[idx].vassal_contract = None;
            continue;
        }
        if let Some(liege_id) = liege_opt {
            let mut invalid = liege_id == tid;
            if !invalid {
                match world.title(liege_id) {
                    Some(lt) if lt.dissolved_year.is_none() && lt.tier > my_tier => {}
                    _ => invalid = true,
                }
            }
            if !invalid {
                let mut cur = Some(liege_id);
                let mut seen = BTreeSet::new();
                while let Some(c) = cur {
                    if c == tid || !seen.insert(c) {
                        invalid = true;
                        break;
                    }
                    cur = world.title(c).and_then(|t| t.de_facto_liege);
                }
            }
            if invalid {
                // If an intermediate liege dissolved, reparent upward to its nearest living higher-tier liege
                // (or an active fealty-locked crown) instead of accidentally making a locked vassal independent!
                let mut reparent: Option<TitleId> = None;
                let mut cur = world.title(liege_id).and_then(|lt| lt.de_facto_liege);
                for _ in 0..6 {
                    let Some(cid) = cur else { break };
                    if cid != tid
                        && world
                            .title(cid)
                            .is_some_and(|t| t.dissolved_year.is_none() && t.tier > my_tier)
                    {
                        reparent = Some(cid);
                        break;
                    }
                    cur = world.title(cid).and_then(|t| t.de_facto_liege);
                }
                if reparent.is_none() {
                    if let Some(town_id) = world.titles[idx].town_id {
                        reparent = world
                            .town_locks
                            .town_fealty_lock_until
                            .iter()
                            .find_map(|(&(lt, lid), &until)| {
                                if lt == town_id
                                    && until > year
                                    && lid != tid
                                    && world.title(lid).is_some_and(|t| {
                                        t.dissolved_year.is_none() && t.tier > my_tier
                                    })
                                {
                                    Some(lid)
                                } else {
                                    None
                                }
                            });
                    }
                }
                world.titles[idx].de_facto_liege = reparent;
                if reparent.is_none() {
                    world.titles[idx].vassal_contract = None;
                    // Former liege dissolved with no living superior: clear obsolete rebellion lockdown on all subordinate towns!
                    for town_id in subordinate_towns(world, tid) {
                        world.town_locks.crushed_rebellion_until.remove(&town_id);
                    }
                }
            }
        }
    }

    // 3. Dissolve higher-tier titles (Duchy/Kingdom/Empire) that govern 0 living towns cleanly
    for idx in 0..title_count {
        let tid = TitleId(idx as u32);
        let is_higher_active = world.titles[idx].dissolved_year.is_none()
            && world.titles[idx].tier > TitleTier::Barony;
        if is_higher_active && subordinate_towns(world, tid).is_empty() {
            dissolve_ruined_title_cleanly(world, tid, "Last town fell to ruin");
        }
    }

    // 4. Ensure every active title has a living holder (`headless_realms == 0`) & valid capital_town
    for idx in 0..title_count {
        let tid = TitleId(idx as u32);
        if world.titles[idx].dissolved_year.is_some() {
            continue;
        }
        let living_holder = world.titles[idx]
            .holder
            .is_some_and(|h| world.person(h).is_some_and(|p| p.alive));
        if !living_holder {
            if let Some(heir) = choose_heir(world, tid, world.titles[idx].holder) {
                let _ = grant_title(world, tid, heir);
            } else {
                let sub = subordinate_towns(world, tid);
                let fallback_holder = sub
                    .iter()
                    .find_map(|&tw_id| {
                        world.town(tw_id).and_then(|tw| {
                            tw.residents
                                .iter()
                                .copied()
                                .find(|&pid| world.person(pid).is_some_and(|p| p.alive))
                        })
                    })
                    .or_else(|| {
                        world
                            .people
                            .iter()
                            .find(|p| p.alive)
                            .map(|p| p.id)
                    });
                if let Some(fh) = fallback_holder {
                    if !sub.is_empty() {
                        let _ = grant_title(world, tid, fh);
                    } else {
                        dissolve_ruined_title_cleanly(world, tid, "No living heir or domain");
                    }
                } else {
                    dissolve_ruined_title_cleanly(world, tid, "No living heir or domain");
                }
            }
        }
        if world.titles[idx].tier > TitleTier::Barony {
            let cap = realm_capital_town(world, tid);
            world.titles[idx].capital_town = cap;
        }
    }

    // 5. Enforce `dual_capital_rulers == 0`: merge any ruler holding 2+ independent top titles
    let mut safety = 0;
    while safety < 16 {
        safety += 1;
        let mut by_holder: BTreeMap<PersonId, Vec<TitleId>> = BTreeMap::new();
        for t in &world.titles {
            if t.dissolved_year.is_none() && t.de_facto_liege.is_none() {
                if let Some(h) = t.holder {
                    by_holder.entry(h).or_default().push(t.id);
                }
            }
        }
        let mut merged_any = false;
        for (holder, crowns) in by_holder {
            if crowns.len() >= 2 {
                execute_personal_union(world, holder, crowns[0], crowns[1]);
                merged_any = true;
                break;
            }
        }
        if !merged_any {
            break;
        }
    }

    // 6. Enforce Crown Domain vs Vassal mutual exclusivity & update capital_town/peak_towns/regencies
    for idx in 0..world.titles.len() {
        let tid = TitleId(idx as u32);
        sync_title_contract_and_parent(world, tid);
        if world.titles[idx].dissolved_year.is_none() {
            if world.titles[idx].tier > TitleTier::Barony {
                world.titles[idx].capital_town = realm_capital_town(world, tid);
            }
            // LibertyCharter must never leave a feudal vassal Duchy/Kingdom as a FreeCharteredCity!
            if world.titles[idx].de_facto_liege.is_some()
                && world.titles[idx].tier >= TitleTier::Duchy
                && world.titles[idx].government == GovernmentForm::FreeCharteredCity
            {
                let top = top_liege(world, tid);
                if world
                    .title(top)
                    .is_some_and(|lt| lt.government == GovernmentForm::FeudalMonarchy)
                {
                    world.titles[idx].government = GovernmentForm::FeudalMonarchy;
                }
            }
            ensure_regent_for_title(world, tid);
            let sub_count = subordinate_towns(world, tid).len() as u16;
            if sub_count > world.titles[idx].peak_towns {
                let gained = sub_count.saturating_sub(world.titles[idx].peak_towns);
                world.titles[idx].peak_towns = sub_count;
                // Spike Aggressive Expansion threat when an independent realm expands after Year 1
                if world.clock.year > 1 && world.titles[idx].de_facto_liege.is_none() {
                    let spike = ((gained as u8).saturating_mul(10)).min(30);
                    world.titles[idx].threat =
                        world.titles[idx].threat.saturating_add(spike).min(100);
                }
            }
        }
    }

    // 7. Reconcile SocialRole for ALL living people (zero misclassified Archons/Rulers & zero tenant rulers!)
    //    Precompute active holder/regent/HoF maps once in O(titles + faiths) instead of O(people * titles).
    let mut primary_by_holder: BTreeMap<PersonId, (TitleTier, TitleId)> = BTreeMap::new();
    let mut regency_by_person: BTreeMap<PersonId, TitleId> = BTreeMap::new();
    for t in &world.titles {
        if t.dissolved_year.is_some() {
            continue;
        }
        if let Some(h) = t.holder {
            primary_by_holder
                .entry(h)
                .and_modify(|cur| {
                    if (t.tier, std::cmp::Reverse(t.id.0)) > (cur.0, std::cmp::Reverse(cur.1.0)) {
                        *cur = (t.tier, t.id);
                    }
                })
                .or_insert((t.tier, t.id));
        }
        if let Some(ref r) = t.regent {
            regency_by_person.entry(r.regent_id).or_insert(t.id);
        }
    }
    let mut hof_by_person: BTreeMap<PersonId, crate::id::FaithId> = BTreeMap::new();
    for f in &world.faiths {
        if let Some(h) = f.head_of_faith {
            hof_by_person.entry(h).or_insert(f.id);
        }
    }

    let people_len = world.people.len();
    let start_idx = 0usize; // Full scan guarantees zero stale SocialRole::Ruler even if first_alive_person drifted
    let mut hostages: Vec<(PersonId, TitleId, TownId)> = Vec::new();
    for idx in start_idx..people_len {
        let pid = PersonId(idx as u32);
        let (alive, age, cur_role, house, hostage_of, home_town) = {
            let p = &world.people[idx];
            (
                p.alive,
                p.age,
                p.role,
                p.house_id,
                p.is_diplomatic_hostage_of,
                p.home_town,
            )
        };
        if !alive {
            continue;
        }
        if let Some(cap_r) = hostage_of {
            hostages.push((pid, cap_r, home_town));
        }
        if age < 16 {
            // Children always hold SocialRole::Child and NEVER tenant labor
            if !matches!(cur_role, SocialRole::Child) {
                world.people[idx].role = SocialRole::Child;
            }
            if primary_by_holder.contains_key(&pid)
                || regency_by_person.contains_key(&pid)
                || hof_by_person.contains_key(&pid)
            {
                for prop in &mut world.properties {
                    prop.tenants.retain(|&id| id != pid);
                    prop.apprentices.retain(|&id| id != pid);
                }
            }
            continue;
        }

        if let Some(&(_, pt)) = primary_by_holder.get(&pid) {
            if cur_role != (SocialRole::Ruler { primary_title: pt }) {
                crate::people::promote_to_ruler_or_noble(
                    world,
                    pid,
                    SocialRole::Ruler { primary_title: pt },
                );
            }
            ensure_ruler_residency(world, pid, pt);
        } else if let Some(&rt) = regency_by_person.get(&pid) {
            // Keep `title.holder` as the sole `SocialRole::Ruler { primary_title }` (`duplicate_title_rulers == 0`);
            // Regents keep a non-conflicting menial-exempt role (`Clergy` / `LandedNoble`) while tracked in `title.regent`.
            if matches!(
                cur_role,
                SocialRole::Ruler { .. }
                    | SocialRole::Commoner { .. }
                    | SocialRole::Burgher { .. }
                    | SocialRole::ImpoverishedGentry { .. }
                    | SocialRole::Outcast { .. }
            ) {
                ensure_regent_non_conflicting_role(world, pid, rt);
            } else {
                for prop in &mut world.properties {
                    prop.tenants.retain(|&id| id != pid);
                    prop.apprentices.retain(|&id| id != pid);
                }
            }
        } else if let Some(&faith_id) = hof_by_person.get(&pid) {
            let desired = SocialRole::Clergy {
                faith: faith_id,
                is_head: true,
            };
            if cur_role != desired {
                crate::people::promote_to_ruler_or_noble(world, pid, desired);
            }
        } else if matches!(
            cur_role,
            SocialRole::Outcast {
                kind: crate::types::OutcastKind::Outlaw
            }
        ) {
            if world.people[idx].home_property.is_some()
                || !world.people[idx].owned_properties.is_empty()
            {
                crate::politics::strip_outlaw_properties(world, pid);
            }
        } else if matches!(cur_role, SocialRole::Ruler { .. }) {
            let has_estate = world.people[idx].owned_properties.iter().any(|&prid| {
                world
                    .properties
                    .get(prid.index())
                    .is_some_and(|pr| pr.is_noble_estate)
            });
            world.people[idx].role = if has_estate {
                SocialRole::LandedNoble { house }
            } else {
                SocialRole::ImpoverishedGentry { house }
            };
        }
        let exiled_bt = world.people[idx].exiled_from.or(match world.people[idx].activity {
            ActivityMode::WildernessExile { banished_from, .. } => Some(banished_from),
            _ => None,
        });
        if let Some(banished_from) = exiled_bt {
            crate::travel::enforce_exile_integrity_for_person(world, pid, banished_from);
        }
    }

    // 8. Scrub any stale/dead/imprisoned/locked faction leaders or members immediately
    crate::politics::scrub_invalid_faction_members(world);

    // 8b. Disband any active armies belonging to a dissolved title (`fracture_orphaned_vassal_or_army == 0`)
    let orphaned_armies: Vec<crate::id::ArmyId> = world
        .armies
        .iter()
        .filter(|a| {
            a.active
                && world
                    .title(a.realm_id)
                    .is_some_and(|t| t.dissolved_year.is_some())
        })
        .map(|a| a.id)
        .collect();
    for aid in orphaned_armies {
        crate::war::disband_army(world, aid);
    }

    // 9. Keep royal Alliances strictly held by living non-Commoner, non-Child sovereigns
    //    (`commoner_royal_alliances == 0`): downgrade child-monarch alliances to NonAggression
    //    and drop dissolved/headless alliances cleanly.
    let mut drop_pacts: Vec<crate::id::PactId> = Vec::new();
    let mut downgrade_pacts: Vec<crate::id::PactId> = Vec::new();
    for pact in &world.pacts {
        if pact.kind != crate::types::PactKind::Alliance {
            continue;
        }
        let check_realm = |rid: TitleId| -> (bool, bool) {
            let Some(t) = world.title(rid) else {
                return (false, false);
            };
            if t.dissolved_year.is_some() || t.de_facto_liege.is_some() {
                return (false, false);
            }
            let Some(h) = t.holder else {
                return (false, false);
            };
            let Some(p) = world.person(h) else {
                return (false, false);
            };
            if !p.alive {
                return (false, false);
            }
            let role_ok = !matches!(p.role, SocialRole::Commoner { .. } | SocialRole::Child);
            (true, role_ok)
        };
        let (a_alive, a_role_ok) = check_realm(pact.realm_a);
        let (b_alive, b_role_ok) = check_realm(pact.realm_b);
        if !a_alive || !b_alive {
            drop_pacts.push(pact.id);
        } else if !a_role_ok || !b_role_ok {
            downgrade_pacts.push(pact.id);
        }
    }
    if !drop_pacts.is_empty() {
        world.pacts.retain(|p| !drop_pacts.contains(&p.id));
    }
    for pid in downgrade_pacts {
        if let Some(p) = world.pacts.iter_mut().find(|p| p.id == pid) {
            p.kind = crate::types::PactKind::NonAggression;
        }
    }

    // 10. Keep all living diplomatic hostages inside their captor realm (`hostage_outside_captor_realm == 0`)
    if !hostages.is_empty() {
        crate::diplomacy::reconcile_diplomatic_hostage_list(world, hostages);
    }
}

/// Annual feudal maintenance: people growth/coming-of-age, Tenure Loyalty increments,
/// Regency entrenchment, 35-year De Jure Drift, 20-year / 5+ town De Jure Empire Cementation,
/// Reunification Claims, Domain Limit title grants, and organic Duchy/Vassal Kingdom creation.
pub fn step_year_titles(world: &mut SimWorld) {
    // 0. Annual people lifecycle (coming of age at 16, wards/hostages, coping stress, social mobility)
    crate::people::step_year_people(world);

    let year = world.clock.year;
    world.town_locks.prune_expired(year);
    let title_count = world.titles.len();

    // 1. Tenure Loyalty (+1 yr), 35-year De Jure Drift, and Regency progression
    for idx in 0..title_count {
        let tid = TitleId(idx as u32);
        let (dissolved, de_facto_liege, tier, holder) = {
            let t = &world.titles[idx];
            (t.dissolved_year.is_some(), t.de_facto_liege, t.tier, t.holder)
        };
        if dissolved {
            continue;
        }

        // Increment tenure loyalty on vassal titles
        if de_facto_liege.is_some() {
            world.titles[idx].tenure_years_under_liege =
                world.titles[idx].tenure_years_under_liege.saturating_add(1);
        } else if world.titles[idx].threat > 0 {
            // Aggressive Expansion threat decays organically in peace (faster when not at war)
            let at_war = world.active_wars.iter().any(|w| w.involves(tid));
            let decay = if at_war { 1 } else { 3 };
            world.titles[idx].threat = world.titles[idx].threat.saturating_sub(decay);
        }

        // 35-year De Jure Drift for non-De Jure subordinate Baronies & Duchies under a Kingdom/Empire
        if matches!(tier, TitleTier::Barony | TitleTier::Duchy) && de_facto_liege.is_some() {
            let top = top_liege(world, tid);
            let top_tier = world.title(top).map(|x| x.tier).unwrap_or(TitleTier::Barony);
            let cur_dj = world.titles[idx].de_jure_liege;
            let already_dj = cur_dj == Some(top)
                || cur_dj
                    .and_then(|d| world.title(d))
                    .is_some_and(|dt| dt.de_jure_liege == Some(top));
            if top_tier >= TitleTier::Kingdom && !already_dj {
                let mut drift = world.titles[idx]
                    .de_jure_drift
                    .clone()
                    .unwrap_or(DeJureDrift {
                        target_crown: top,
                        years: 0,
                    });
                if drift.target_crown == top {
                    drift.years = drift.years.saturating_add(1);
                } else {
                    drift = DeJureDrift {
                        target_crown: top,
                        years: 1,
                    };
                }
                if drift.years >= DE_JURE_DRIFT_YEARS {
                    world.titles[idx].de_jure_liege = Some(top);
                    world.titles[idx].de_jure_drift = None;
                    world.counters.de_jure_drifts_completed =
                        world.counters.de_jure_drifts_completed.saturating_add(1);
                    let t_name = world.titles[idx].name.clone();
                    let top_name = world
                        .title(top)
                        .map(|x| x.name.clone())
                        .unwrap_or_default();
                    let town_opt = realm_capital_town(world, tid);
                    let tile = town_opt.and_then(|tw| world.town(tw).map(|x| x.center));
                    crate::chronicle::log_chronicle(
                        world,
                        ChronicleCategory::Politics,
                        true,
                        format!("{} drifted De Jure into {}", t_name, top_name),
                        format!(
                            "Completed {} uninterrupted years beneath {}.",
                            DE_JURE_DRIFT_YEARS, top_name
                        ),
                        town_opt,
                        tile,
                        holder.into_iter().collect(),
                        None,
                    );
                } else {
                    world.titles[idx].de_jure_drift = Some(drift);
                }
            } else {
                world.titles[idx].de_jure_drift = None;
            }
        }

        // Child Regency entrenchment & embezzlement risk
        if let Some(reg) = world.titles[idx].regent.clone() {
            let still_child = holder.is_some_and(|h| world.person(h).is_some_and(|p| p.alive && p.age < 16));
            if !still_child {
                world.titles[idx].regent = None;
            } else if let Some(rp) = world.person(reg.regent_id).cloned() {
                if !rp.alive || crate::people::is_imprisoned(world, rp.id) {
                    world.titles[idx].regent = None;
                    ensure_regent_for_title(world, tid);
                } else {
                    let ambition = rp.mind.ambitious_vs_content;
                    let greed = -rp.mind.generous_vs_greedy;
                    let betrayal_score = crate::people::personality_decision_score(
                        world,
                        rp.id,
                        holder,
                        crate::people::DecisionKind::Betrayal,
                    );
                    let gain = (6
                        + (ambition as i16 / 15)
                        + (betrayal_score / 20)
                        + if rp.traits.contains(&Trait::Ambitious) { 5 } else { 0 })
                        .clamp(1, 20) as u8;
                    let mut new_entrenchment = reg.entrenchment;
                    if let Some(r) = world.titles[idx].regent.as_mut() {
                        r.entrenchment = r.entrenchment.saturating_add(gain).min(100);
                        new_entrenchment = r.entrenchment;
                    }
                    // Embezzlement risk if Greedy/Deceitful Regent
                    if greed > 15
                        || betrayal_score >= 18
                        || rp.traits.contains(&Trait::Greedy)
                        || rp.traits.contains(&Trait::Deceitful)
                    {
                        if let Some(cap) = realm_capital_town(world, tid) {
                            let skimming = world
                                .town(cap)
                                .map(|tw| (tw.treasury / 12).min(25))
                                .unwrap_or(0);
                            if skimming > 0 {
                                let moved = crate::economy::transfer_person_town_gold(
                                    world,
                                    rp.id,
                                    cap,
                                    skimming,
                                    false,
                                );
                                if let Some(r) = world.titles[idx].regent.as_mut() {
                                    r.embezzled_gold = r.embezzled_gold.saturating_add(moved);
                                }
                                world.counters.regency_events_or_coups =
                                    world.counters.regency_events_or_coups.saturating_add(1);
                                // Embezzlement creates a real discoverable Secret!
                                crate::intrigue::ensure_secret(
                                    world,
                                    rp.id,
                                    crate::types::SecretKind::Embezzler,
                                    holder,
                                    format!(
                                        "{} embezzled crown treasury during a child regency.",
                                        world.full_name(rp.id)
                                    ),
                                );
                            }
                        }
                    }
                    // Entrenched ambitious Regent usurpation coup attempt!
                    if new_entrenchment >= 75
                        && betrayal_score >= 22
                        && world.inhabited_person != holder
                        && world.rng.chance_pct(24)
                    {
                        let r_name = world.full_name(rp.id);
                        let t_name = world.titles[idx].name.clone();
                        let cap = realm_capital_town(world, tid);
                        let tile = cap.and_then(|c| world.town(c).map(|tw| tw.center));
                        if grant_title(world, tid, rp.id).is_ok() {
                            world.titles[idx].regent = None;
                            world.counters.regency_events_or_coups =
                                world.counters.regency_events_or_coups.saturating_add(1);
                            world.counters.personality_macro_events =
                                world.counters.personality_macro_events.saturating_add(1);
                            if let Some(child_id) = holder {
                                if let Some(cp) = world.person_mut(child_id) {
                                    if !cp.claims.iter().any(|c| c.title_id == tid) {
                                        cp.claims.push(TitleClaim {
                                            title_id: tid,
                                            strong: true,
                                            acquired_year: year,
                                        });
                                    }
                                }
                                crate::people::add_opinion_modifier(
                                    world,
                                    child_id,
                                    rp.id,
                                    "Usurped my crown during regency".to_string(),
                                    -75,
                                    None,
                                );
                            }
                            crate::chronicle::log_chronicle(
                                world,
                                ChronicleCategory::Politics,
                                true,
                                format!("Regent {} usurped {}!", r_name, t_name),
                                "An entrenched regent seized the throne from a child monarch."
                                    .to_string(),
                                cap,
                                tile,
                                vec![rp.id],
                                None,
                            );
                        }
                    }
                }
            }
        }
    }

    // 2. Grant Reunification Claims when a De Jure holding sits under a foreign realm
    for idx in 0..world.titles.len() {
        let tid = TitleId(idx as u32);
        let (dissolved, dj_opt) = {
            let t = &world.titles[idx];
            (t.dissolved_year.is_some(), t.de_jure_liege)
        };
        if dissolved {
            continue;
        }
        let Some(dj_liege) = dj_opt else {
            continue;
        };
        let dj_top = top_liege(world, dj_liege);
        let df_top = top_liege(world, tid);
        if dj_top != df_top {
            if let Some(dj_holder) = world
                .title(dj_top)
                .filter(|t| t.dissolved_year.is_none())
                .and_then(|t| t.holder)
            {
                if let Some(p) = world.person_mut(dj_holder) {
                    if p.alive && !p.claims.iter().any(|c| c.title_id == tid) {
                        p.claims.push(TitleClaim {
                            title_id: tid,
                            strong: true,
                            acquired_year: year,
                        });
                    }
                }
            }
        }
    }

    // 3. Independent Realm Progression: Tier promotion, 20-year / 5+ town De Jure Empire Cementation,
    //    Administrative Decadence, Domain Limit grants, and organic Duchy/Vassal Kingdom creation!
    let ind_realms: Vec<TitleId> = world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none())
        .map(|t| t.id)
        .collect();

    for realm_id in ind_realms {
        let Some(rt) = world.title(realm_id).cloned() else {
            continue;
        };
        if rt.dissolved_year.is_some() || rt.de_facto_liege.is_some() {
            continue;
        }
        let Some(holder_id) = rt.holder else {
            continue;
        };
        if !world.person(holder_id).is_some_and(|p| p.alive) {
            continue;
        }
        let towns = realm_towns(world, realm_id);
        let town_count = towns.len();
        let cap_opt = realm_capital_town(world, realm_id);

        // Update legitimacy & decadence organically (no artificial legitimacy floor blocking collapse!)
        let over_domain = domain_baronies(world, holder_id).len().saturating_sub(domain_limit(world, holder_id));
        let (cap_solvent, cap_deep_debt) = cap_opt
            .and_then(|cid| world.town(cid))
            .map(|tw| {
                let solvent = tw.debt_total <= tw.treasury.saturating_mul(2).saturating_add(250);
                let deep = tw.debt_total > tw.treasury.saturating_add(150);
                (solvent, deep)
            })
            .unwrap_or((false, false));
        let at_war = world.active_wars.iter().any(|w| w.involves(realm_id));
        let losing_war = world
            .active_wars
            .iter()
            .any(|w| w.involves(realm_id) && w.score_for(realm_id) <= -25);
        let in_succession_crisis = rt.regent.is_some()
            || world
                .person(holder_id)
                .is_some_and(|p| p.age < 16 || crate::people::is_imprisoned(world, holder_id));
        let ruler_skill = world
            .person(holder_id)
            .map(|p| (p.skills.diplomacy as i16 + p.skills.leadership as i16) / 2)
            .unwrap_or(30);
        let avg_unrest: u32 = if towns.is_empty() {
            0
        } else {
            towns
                .iter()
                .filter_map(|&tid| world.town(tid).map(|tw| tw.unrest as u32))
                .sum::<u32>()
                / (towns.len() as u32)
        };
        let distant_towns = cap_opt
            .and_then(|cid| world.town(cid))
            .map(|cap_tw| {
                towns
                    .iter()
                    .filter(|&&tid| {
                        tid != cap_tw.id
                            && world.town(tid).is_some_and(|tw| {
                                let d = cap_tw
                                    .center
                                    .0
                                    .abs_diff(tw.center.0)
                                    .max(cap_tw.center.1.abs_diff(tw.center.1));
                                (cap_tw.landmass_id != 0
                                    && tw.landmass_id != 0
                                    && cap_tw.landmass_id != tw.landmass_id)
                                    || d > 45
                            })
                    })
                    .count()
            })
            .unwrap_or(0);
        let rebellious_vassals = realm_vassal_titles(world, realm_id)
            .into_iter()
            .filter(|&vid| independence_desire(world, vid) >= 40)
            .count();

        if let Some(mt) = world.title_mut(realm_id) {
            let mut leg = mt.legitimacy as i16;
            let mut dec = mt.administrative_decadence as i16;

            // Positive governance recovery for stable, well-ruled realms
            if !at_war && cap_solvent && !in_succession_crisis && avg_unrest < 35 {
                leg += if ruler_skill >= 45 { 4 } else { 2 };
            }
            if over_domain == 0 && cap_solvent && !in_succession_crisis && avg_unrest < 40 {
                dec -= if ruler_skill >= 45 { 4 } else { 2 };
            }

            // Crisis & overstretch pressures
            if over_domain > 0 {
                dec += (over_domain as i16) * 3;
                leg -= (over_domain as i16).min(4);
            }
            if !cap_solvent {
                leg -= 6;
                dec += 4;
            } else if cap_deep_debt {
                leg -= 2;
                dec += 2;
            }
            if in_succession_crisis {
                leg -= 4;
                dec += 3;
            }
            if losing_war {
                leg -= 5;
                dec += 3;
            }
            if avg_unrest >= 45 {
                leg -= 4;
                dec += 3;
            }
            if mt.tier == TitleTier::Empire && distant_towns >= 2 {
                // Vast empires feel administrative friction from distant/overseas provinces
                let strain = ((distant_towns / 2) as i16).min(4);
                if ruler_skill < 55 || !cap_solvent || in_succession_crisis {
                    dec += strain;
                }
            }
            if rebellious_vassals >= 2 {
                leg -= (rebellious_vassals as i16).min(5);
                dec += 2;
            }
            // High decadence directly erodes imperial legitimacy
            if dec >= 70 {
                leg -= 4;
            }

            mt.administrative_decadence = dec.clamp(0, 100) as u8;
            mt.legitimacy = leg.clamp(0, 100) as u8;
        }

        // Emergent Empire Dissolution / Imperial Fracture when an Empire suffers severe crisis
        if evaluate_empire_dissolution(
            world,
            realm_id,
            holder_id,
            cap_opt,
            cap_solvent,
            in_succession_crisis,
            rebellious_vassals,
            distant_towns,
        ) {
            continue;
        }

        // Organic Barony -> Duchy -> Kingdom promotion
        let mut active_realm = realm_id;
        let cap_dev = cap_opt
            .and_then(|cid| world.town(cid))
            .map(|tw| tw.development)
            .unwrap_or(0);
        let cap_pop = cap_opt
            .and_then(|cid| world.town(cid))
            .map(|tw| tw.residents.len())
            .unwrap_or(0);
        let cap_era = cap_opt
            .and_then(|cid| world.town(cid))
            .map(|tw| tw.era)
            .unwrap_or(crate::types::Era::Era1);

        if rt.tier == TitleTier::Barony && (town_count >= 2 || (cap_era >= crate::types::Era::Era2 && cap_pop >= 26)) {
            if let Ok(new_id) = promote_realm_to_tier(world, active_realm, TitleTier::Duchy) {
                active_realm = new_id;
            }
        }
        let cur_tier = world.title(active_realm).map(|t| t.tier).unwrap_or(TitleTier::Barony);
        if cur_tier == TitleTier::Duchy
            && year >= 18
            && (town_count >= 3
                || (town_count >= 2 && cap_dev >= 45 && year >= 25 && cap_era >= crate::types::Era::Era2))
        {
            if let Ok(new_id) = promote_realm_to_tier(world, active_realm, TitleTier::Kingdom) {
                active_realm = new_id;
                let k_name = world
                    .title(active_realm)
                    .map(|t| t.name.clone())
                    .unwrap_or_default();
                let tile = cap_opt.and_then(|cid| world.town(cid).map(|tw| tw.center));
                if let Some(ct) = tile {
                    let color = world.title(active_realm).map(|t| t.color_idx).unwrap_or(1);
                    world.push_visual_scene(VisualScene {
                        kind: VisualSceneKind::Coronation,
                        tile: ct,
                        secondary_tile: None,
                        realm_color: color,
                        participants: vec![holder_id],
                        ttl_subticks: 20,
                        label: format!("Coronation of {}", k_name),
                    });
                }
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::Politics,
                    true,
                    format!("{} proclaimed {}", world.full_name(holder_id), k_name),
                    format!(
                        "Consolidated {} into a sovereign crown.",
                        text::plural(town_count, "town", "towns")
                    ),
                    cap_opt,
                    tile,
                    vec![holder_id],
                    None,
                );
            }
        }

        // Skip AI structural grants if inhabited player is ruling this realm
        let is_player = world.inhabited_person == Some(holder_id);

        // Capital Gravity: Kingdom & Empire capitals grow in development, empower resident Scholars,
        // and visibly attract skilled Scholars & Master Traders from subordinate realm towns!
        let active_tier = world
            .title(active_realm)
            .map(|t| t.tier)
            .unwrap_or(TitleTier::Barony);
        if active_tier >= TitleTier::Kingdom && town_count >= 2 {
            if let Some(cap_id) = cap_opt {
                let (cap_alive, cap_treasury, cap_under_siege, cap_lm, cap_center, cap_scholars, cap_merchants) =
                    world
                        .town(cap_id)
                        .map(|t| {
                            let mut sch = 0usize;
                            let mut mer = 0usize;
                            for &pid in &t.residents {
                                if let Some(p) = world.person(pid) {
                                    if p.alive && p.age >= 16 {
                                        if matches!(
                                            p.role,
                                            SocialRole::Burgher {
                                                craft: crate::types::CraftKind::Scholar,
                                                ..
                                            }
                                        ) {
                                            sch += 1;
                                        } else if matches!(
                                            p.role,
                                            SocialRole::Burgher {
                                                craft: crate::types::CraftKind::Merchant,
                                                ..
                                            }
                                        ) {
                                            mer += 1;
                                        }
                                    }
                                }
                            }
                            (t.alive, t.treasury, t.under_siege.is_some(), t.landmass_id, t.center, sch, mer)
                        })
                        .unwrap_or((false, 0, true, 0, (1, 1), 0, 0));

                if cap_alive && !cap_under_siege {
                    // 1. Capital development boost while solvent & peaceful + Scholar court research!
                    if let Some(ct) = world.town_mut(cap_id) {
                        if !at_war && cap_solvent && ct.development < 100 {
                            let boost = if active_tier == TitleTier::Empire { 2 } else { 1 };
                            ct.development = ct.development.saturating_add(boost).min(100);
                        }
                        if cap_scholars > 0 {
                            let target_tech = ct.active_research_focus.or_else(|| {
                                TechId::ALL
                                    .iter()
                                    .copied()
                                    .find(|tech| !ct.known_techs.contains(tech) && tech.era() <= ct.era)
                            });
                            if let Some(tech) = target_tech {
                                let gain = ((cap_scholars as u16) * 40).min(160);
                                let entry = ct.tech_progress.entry(tech).or_insert(0);
                                *entry = (*entry).saturating_add(gain).min(tech.cost());
                            }
                        }
                    }

                    // 2. Attract a skilled Scholar or Master Trader from a subordinate town (with 15g patronage!)
                    if cap_treasury >= 120 && (cap_scholars < 3 || cap_merchants < 4) {
                        let want_scholar = cap_scholars < 3;
                        let candidate = towns.iter().copied().filter(|&tid| tid != cap_id).find_map(|src_tid| {
                            let src_t = world.town(src_tid)?;
                            if !src_t.alive || src_t.under_siege.is_some() || src_t.residents.len() < 12 {
                                return None;
                            }
                            let pick = src_t.residents.iter().copied().find(|&pid| {
                                Some(pid) != world.inhabited_person
                                    && !is_sitting_ruler(world, pid)
                                    && world.person(pid).is_some_and(|p| {
                                        p.alive
                                            && (18..=52).contains(&p.age)
                                            && !p.occupation_locked
                                            && p.exiled_from != Some(cap_id)
                                            && matches!(p.activity, ActivityMode::InTown { .. })
                                            && !matches!(p.role, SocialRole::Ruler { .. } | SocialRole::LandedNoble { .. })
                                            && if want_scholar {
                                                p.skills.scholarship >= 38
                                                    || matches!(
                                                        p.role,
                                                        SocialRole::Burgher {
                                                            craft: crate::types::CraftKind::Scholar,
                                                            ..
                                                        }
                                                    )
                                            } else {
                                                p.skills.trading >= 42
                                                    || matches!(
                                                        p.role,
                                                        SocialRole::Burgher {
                                                            craft: crate::types::CraftKind::Merchant,
                                                            ..
                                                        }
                                                    )
                                            }
                                    })
                            })?;
                            Some((src_tid, src_t.landmass_id, src_t.center, src_t.name.clone(), pick))
                        });

                        if let Some((src_tid, src_lm, src_center, src_name, migrant)) = candidate {
                            let stipend = crate::economy::transfer_person_town_gold(world, migrant, cap_id, 15, false);
                            if let Some(st) = world.town_mut(src_tid) {
                                st.residents.retain(|&id| id != migrant);
                            }
                            for prop in &mut world.properties {
                                if prop.town_id == src_tid {
                                    prop.tenants.retain(|&id| id != migrant);
                                    prop.apprentices.retain(|&id| id != migrant);
                                }
                            }
                            if let Some(mp) = world.person_mut(migrant) {
                                mp.home_property = None;
                            }
                            if let Some(ct) = world.town_mut(cap_id) {
                                if !ct.residents.contains(&migrant) {
                                    ct.residents.push(migrant);
                                }
                            }
                            let same_lm = cap_lm != 0 && cap_lm == src_lm;
                            let walk_path = if same_lm {
                                crate::topology::find_land_route(world, src_center, cap_center)
                                    .unwrap_or_default()
                            } else {
                                Vec::new()
                            };
                            if let Some(mp) = world.person_mut(migrant) {
                                mp.home_town = cap_id;
                                mp.workplace = None;
                                mp.role = SocialRole::Burgher {
                                    craft: if want_scholar {
                                        crate::types::CraftKind::Scholar
                                    } else {
                                        crate::types::CraftKind::Merchant
                                    },
                                    rank: crate::types::BurgherRank::Master,
                                };
                                if same_lm && !walk_path.is_empty() {
                                    mp.carrying = crate::types::CarryKind::Scroll;
                                    mp.activity = ActivityMode::InFieldMission {
                                        mission: crate::types::FieldMission {
                                            kind: crate::types::FieldMissionKind::DiplomaticEnvoy,
                                            origin_town: cap_id,
                                            target_tile: cap_center,
                                            rations_days: 30,
                                            camped_tonight: false,
                                            sponsor_id: Some(holder_id),
                                            returning_home: true,
                                            path: walk_path,
                                            discovered_towns: Vec::new(),
        pending_proposal: None,
        target_realm: None,
                                        },
                                    };
                                    crate::travel::register_field_traveler(world, migrant);
                                } else {
                                    mp.prev_tile = mp.tile;
                                    mp.tile = cap_center;
                                }
                            }
                            let cap_name = world.town(cap_id).map(|t| t.name.clone()).unwrap_or_default();
                            let role_word = if want_scholar { "Scholar" } else { "Master Trader" };
                            crate::chronicle::log_chronicle(
                                world,
                                ChronicleCategory::Economy,
                                false,
                                format!(
                                    "{} {} moved from {} to the court of {}",
                                    role_word,
                                    world.full_name(migrant),
                                    src_name,
                                    cap_name
                                ),
                                format!(
                                    "Royal patronage ({}g) drew talent to the realm capital.",
                                    stipend
                                ),
                                Some(cap_id),
                                Some(cap_center),
                                vec![migrant, holder_id],
                                None,
                            );
                        }
                    }
                }
            }
        }

        // AI Organic Domain Limit management & `Grant Title`
        if !is_player && world.person(holder_id).is_some_and(|p| p.age >= 16) {
            ai_manage_domain_and_feudal_tiers(world, active_realm, holder_id);
        }

        // 20-year / 5+ town De Jure Empire Cementation (`Empire of [Name]`)
        let has_duchy_or_vk = world.titles.iter().any(|t| {
            t.dissolved_year.is_none()
                && t.id != active_realm
                && matches!(t.tier, TitleTier::Duchy | TitleTier::Kingdom)
                && top_liege(world, t.id) == active_realm
        });
        let latest_town_count = realm_towns(world, active_realm).len();
        let (legitimacy, already_cemented, golden_yrs) = world
            .title(active_realm)
            .map(|t| (t.legitimacy, t.de_jure_cemented, t.golden_age_years))
            .unwrap_or((0, true, 0));

        let mega_kingdom_ready = latest_town_count >= 12 && (has_duchy_or_vk || latest_town_count >= 14);
        if !already_cemented
            && ((latest_town_count >= EMPIRE_CEMENT_MIN_TOWNS
                && has_duchy_or_vk
                && legitimacy >= 60
                && cap_solvent)
                || mega_kingdom_ready)
        {
            let next_yrs = golden_yrs.saturating_add(if mega_kingdom_ready { 4 } else { 1 });
            if let Some(mt) = world.title_mut(active_realm) {
                mt.golden_age_years = next_yrs;
            }
            if next_yrs >= EMPIRE_CEMENT_YEARS || latest_town_count >= 15 {
                if let Ok(emp_id) = promote_realm_to_tier(world, active_realm, TitleTier::Empire) {
                    let base = cap_opt
                        .and_then(|cid| world.town(cid).map(|tw| tw.name.clone()))
                        .unwrap_or_else(|| {
                            world.title(emp_id).map(|t| t.name.clone()).unwrap_or_default()
                        });
                    let raw_emp_name = format_title_name(TitleTier::Empire, rt.government, &base);
                    let emp_name = ensure_unique_realm_name(world, &raw_emp_name, Some(emp_id));
                    if let Some(et) = world.title_mut(emp_id) {
                        et.name = emp_name.clone();
                        et.de_jure_cemented = true;
                        et.peak_tier = TitleTier::Empire;
                        et.legitimacy = (et.legitimacy + 15).min(100);
                    }
                    // Anchor De Jure liege for all current subordinate duchies & kingdoms
                    for i in 0..world.titles.len() {
                        let cid = TitleId(i as u32);
                        if world.titles[i].dissolved_year.is_none()
                            && cid != emp_id
                            && matches!(world.titles[i].tier, TitleTier::Duchy | TitleTier::Kingdom)
                            && top_liege(world, cid) == emp_id
                        {
                            world.titles[i].de_jure_liege = Some(emp_id);
                        }
                    }
                    world.counters.de_jure_empires_cemented =
                        world.counters.de_jure_empires_cemented.saturating_add(1);
                    let tile = cap_opt.and_then(|cid| world.town(cid).map(|tw| tw.center));
                    if let Some(ct) = tile {
                        let color = world.title(emp_id).map(|t| t.color_idx).unwrap_or(1);
                        world.push_visual_scene(VisualScene {
                            kind: VisualSceneKind::Coronation,
                            tile: ct,
                            secondary_tile: None,
                            realm_color: color,
                            participants: vec![holder_id],
                            ttl_subticks: 24,
                            label: format!("Imperial Coronation of {}", emp_name),
                        });
                    }
                    crate::chronicle::log_chronicle(
                        world,
                        ChronicleCategory::Politics,
                        true,
                        format!(
                            "{} cemented the De Jure {}!",
                            world.full_name(holder_id),
                            emp_name
                        ),
                        format!(
                            "Sustained {} and imperial legitimacy for {} uninterrupted years.",
                            text::plural(latest_town_count, "town", "towns"),
                            EMPIRE_CEMENT_YEARS
                        ),
                        cap_opt,
                        tile,
                        vec![holder_id],
                        None,
                    );
                }
            }
        } else if !already_cemented && latest_town_count < EMPIRE_CEMENT_MIN_TOWNS {
            if let Some(mt) = world.title_mut(active_realm) {
                mt.golden_age_years = mt.golden_age_years.saturating_sub(2);
            }
        }
    }

    // 4. Multi-tier Vassal Chain Delegation: AI Vassal Dukes & Vassal Kings over Domain Limit
    //    grant surplus non-capital Baronies to loyal sub-vassals beneath their Duchy/Kingdom!
    let sub_lieges: Vec<(TitleId, PersonId)> = world
        .titles
        .iter()
        .filter_map(|t| {
            if t.dissolved_year.is_some()
                || t.de_facto_liege.is_none()
                || !matches!(t.tier, TitleTier::Duchy | TitleTier::Kingdom)
            {
                return None;
            }
            let holder = t.holder?;
            if world.inhabited_person == Some(holder) {
                return None;
            }
            let top = top_liege(world, t.id);
            if world.title(top).and_then(|tt| tt.holder) == Some(holder) {
                return None;
            }
            Some((t.id, holder))
        })
        .collect();
    for (vassal_realm, v_holder) in sub_lieges {
        if !world.person(v_holder).is_some_and(|p| p.alive && p.age >= 16) {
            continue;
        }
        let limit = domain_limit(world, v_holder);
        let mut held_here: Vec<TitleId> = domain_baronies(world, v_holder)
            .into_iter()
            .filter(|&bid| world.title(bid).and_then(|b| b.de_facto_liege) == Some(vassal_realm))
            .collect();
        if held_here.len() <= limit {
            continue;
        }
        let v_cap = realm_capital_town(world, vassal_realm);
        held_here.retain(|&bid| world.title(bid).and_then(|b| b.town_id) != v_cap);
        let top_realm = top_liege(world, vassal_realm);
        let excess = held_here.len().min(domain_baronies(world, v_holder).len().saturating_sub(limit));
        for bid in held_here.into_iter().take(excess) {
            let town_id = world.title(bid).and_then(|b| b.town_id);
            if let Some(recipient) = pick_loyal_recipient(world, v_holder, top_realm, town_id) {
                if grant_title(world, bid, recipient).is_ok() {
                    if let Some(bt) = world.title_mut(bid) {
                        bt.fealty_sworn_year = Some(year);
                    }
                    if let Some(tid) = town_id {
                        world.town_locks.stamp_fealty_lock(
                            tid,
                            top_realm,
                            year,
                            crate::types::TOWN_FEALTY_LOCK_YEARS,
                        );
                    }
                    crate::people::add_opinion_modifier(
                        world,
                        recipient,
                        v_holder,
                        "Granted me a vassal holding".to_string(),
                        35,
                        Some(20),
                    );
                }
            }
        }
    }

    reconcile_all_titles(world);
}

/// Evaluates emergent Empire Dissolution / Imperial Fracture for an independent `TitleTier::Empire`.
/// Well-ruled empires (low decadence, healthy legitimacy, solvent) NEVER fracture; severely
/// decaying/overstretched/crisis-ridden empires dissolve organically into successor realms!
#[allow(clippy::too_many_arguments)]
fn evaluate_empire_dissolution(
    world: &mut SimWorld,
    empire_id: TitleId,
    holder_id: PersonId,
    cap_opt: Option<TownId>,
    cap_solvent: bool,
    in_succession_crisis: bool,
    rebellious_vassals: usize,
    distant_towns: usize,
) -> bool {
    let Some((tier, dec, leg, emp_name)) = world
        .title(empire_id)
        .filter(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none())
        .map(|t| (t.tier, t.administrative_decadence, t.legitimacy, t.name.clone()))
    else {
        return false;
    };
    if !matches!(tier, TitleTier::Kingdom | TitleTier::Empire) {
        return false;
    }
    if tier == TitleTier::Kingdom && realm_towns(world, empire_id).len() < 4 {
        return false;
    }

    // Well-ruled empires remain completely stable!
    if leg >= 45 && dec < 65 {
        return false;
    }

    let has_active_dissolution_faction = world.factions.iter().any(|f| {
        f.active
            && f.target_realm == empire_id
            && matches!(
                f.kind,
                crate::types::FactionKind::Independence | crate::types::FactionKind::Claimant
            )
            && f.discontent >= 65
    });
    let severe_collapse = (dec >= 75 && leg <= 25)
        || (dec >= 85 && leg <= 35)
        || (leg <= 12 && (dec >= 50 || !cap_solvent || in_succession_crisis))
        || (dec >= 65
            && leg <= 30
            && ((!cap_solvent as usize)
                + (in_succession_crisis as usize)
                + usize::from(rebellious_vassals >= 1 || has_active_dissolution_faction)
                + usize::from(distant_towns >= 2)
                >= 2));
    if !severe_collapse {
        return false;
    }

    let year = world.clock.year;
    let all_emp_towns = realm_towns(world, empire_id);
    let tile = cap_opt.and_then(|cid| world.town(cid).map(|tw| tw.center));

    // Multi-Vassal Independence Ultimatum: gather dissatisfied vassals who band together
    // instead of abruptly shattering the realm out of thin air!
    let petitioning_vassals: Vec<TitleId> = direct_vassal_titles(world, empire_id)
        .into_iter()
        .filter(|&vt| {
            world.title(vt).is_some_and(|t| {
                t.dissolved_year.is_none()
                    && t.holder.is_some()
                    && t.holder != Some(holder_id)
            })
        })
        .collect();
    let vassal_names: Vec<String> = petitioning_vassals
        .iter()
        .take(4)
        .filter_map(|&vt| world.title(vt).map(|t| t.name.clone()))
        .collect();
    let coalition_label = if vassal_names.is_empty() {
        "provincial governors".to_string()
    } else {
        vassal_names.join(", ")
    };

    let mut ultimatum_actors = vec![holder_id];
    for &vt in petitioning_vassals.iter().take(3) {
        if let Some(vh) = world.title(vt).and_then(|t| t.holder) {
            if !ultimatum_actors.contains(&vh) {
                ultimatum_actors.push(vh);
            }
        }
    }

    let ultimatum_cid = crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Politics,
        true,
        format!(
            "Multi-Vassal Independence Ultimatum delivered to {} ({})",
            emp_name, coalition_label
        ),
        format!(
            "Sustained decadence ({}%), collapsed legitimacy ({}%), and provincial defiance united {} behind an independence ultimatum.",
            dec, leg, coalition_label
        ),
        cap_opt,
        tile,
        ultimatum_actors,
        None,
    );

    // Ruler decision: a defiant, brave sovereign can reject the ultimatum and fight an Independence War
    // if petitioning vassals are legally eligible to wage war; otherwise the crown yields to orderly secession!
    let sovereign_defiant = world.person(holder_id).is_some_and(|p| {
        p.alive
            && p.age >= 16
            && (p.mind.brave_vs_cautious >= 25 || p.traits.contains(&Trait::Brave))
            && cap_solvent
            && !in_succession_crisis
    });
    if sovereign_defiant && petitioning_vassals.len() >= 2 {
        let lead_vassal = petitioning_vassals[0];
        if crate::war::can_start_or_join_war(
            world,
            lead_vassal,
            empire_id,
            crate::types::WarType::Independence,
        )
        .is_ok()
        {
            if let Ok(war_id) = crate::war::declare_war(
                world,
                lead_vassal,
                empire_id,
                crate::types::WarType::Independence,
                cap_opt,
                None,
            ) {
                if let Some(war) = world.active_wars.iter_mut().find(|w| w.id == war_id) {
                    for &vt in &petitioning_vassals {
                        if !war.attackers.contains(&vt) {
                            war.attackers.push(vt);
                            if let Some(vname) = world.titles.get(vt.index()).map(|t| t.name.clone()) {
                                war.attacker_names_snapshot.push(vname);
                            }
                        }
                    }
                }
                crate::chronicle::log_chronicle(
                    world,
                    ChronicleCategory::War,
                    true,
                    format!(
                        "{} defied the independence ultimatum, sparking civil war across {}",
                        world.full_name(holder_id),
                        emp_name
                    ),
                    format!(
                        "Refusal to grant independence to {} plunged {} into open secession war.",
                        coalition_label, emp_name
                    ),
                    cap_opt,
                    tile,
                    vec![holder_id],
                    Some(ultimatum_cid),
                );
                return true;
            }
        }
    }

    // 1. Orderly secession / crown dissolution: cleanly settle any active wars involving the
    //    dissolving crown so zero dissolved titles ever linger in `world.active_wars`!
    let emp_wars: Vec<crate::id::WarId> = world
        .active_wars
        .iter()
        .filter(|w| w.involves(empire_id))
        .map(|w| w.id)
        .collect();
    for wid in emp_wars {
        crate::war::end_war(world, wid, crate::types::WarOutcome::WhitePeace);
    }

    // 2. Dissolve the Imperial crown itself
    if let Some(et) = world.title_mut(empire_id) {
        et.dissolved_year = Some(year);
        et.de_facto_liege = None;
        et.vassal_contract = None;
        et.regent = None;
        et.de_jure_cemented = false;
        et.golden_age_years = 0;
    }

    // 3. Clear imperial fealty locks & rebellion lockdowns for the dissolved empire's towns
    //    so successor independence never trips `illegal_town_independence`!
    for &tid in &all_emp_towns {
        world.town_locks.crushed_rebellion_until.remove(&tid);
    }
    world
        .town_locks
        .town_fealty_lock_until
        .retain(|&(_, lid), _| lid != empire_id);
    world
        .pacts
        .retain(|p| p.realm_a != empire_id && p.realm_b != empire_id);
    for fac in &mut world.factions {
        if fac.target_realm == empire_id {
            fac.active = false;
        }
    }

    // 4. Release all direct subordinate Kingdoms, Duchies & Baronies from the dissolved Empire
    let direct_subs: Vec<TitleId> = world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none() && t.de_facto_liege == Some(empire_id))
        .map(|t| t.id)
        .collect();

    let mut distinct_successors = 0usize;
    let mut emperor_direct_subs: Vec<TitleId> = Vec::new();
    for sub_id in direct_subs {
        let sub_holder = world.title(sub_id).and_then(|t| t.holder);
        if let Some(st) = world.title_mut(sub_id) {
            st.de_facto_liege = None;
            st.vassal_contract = None;
            if st.de_jure_liege == Some(empire_id) {
                st.de_jure_liege = None;
            }
        }
        if sub_holder == Some(holder_id) {
            emperor_direct_subs.push(sub_id);
        } else {
            distinct_successors += 1;
        }
    }
    // Also clear any lingering De Jure links pointing to the dissolved Empire
    for t in &mut world.titles {
        if t.de_jure_liege == Some(empire_id) {
            t.de_jure_liege = None;
        }
    }

    // 5. Break off distant/provincial crown holdings held directly by the fallen Emperor
    //    so even a centralized empire without vassals genuinely fractures into successor states!
    let cap_center = cap_opt.and_then(|cid| world.town(cid).map(|tw| tw.center));
    let mut non_cap_subs: Vec<(u16, TitleId)> = emperor_direct_subs
        .into_iter()
        .filter(|&sid| {
            let sub_towns = subordinate_towns(world, sid);
            cap_opt.is_none_or(|cid| !sub_towns.contains(&cid))
        })
        .map(|sid| {
            let d = realm_capital_town(world, sid)
                .and_then(|tid| world.town(tid).map(|tw| tw.center))
                .zip(cap_center)
                .map(|(a, b)| a.0.abs_diff(b.0).max(a.1.abs_diff(b.1)))
                .unwrap_or(50);
            (d, sid)
        })
        .collect();
    // Farthest provinces break away first
    non_cap_subs.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.0.cmp(&b.1.0)));

    let target_breakaways = if distinct_successors >= 2 {
        non_cap_subs.len() / 2
    } else {
        non_cap_subs.len().saturating_sub(if non_cap_subs.len() >= 3 { 1 } else { 0 })
    };
    for (_, break_tid) in non_cap_subs.into_iter().take(target_breakaways) {
        let b_town = realm_capital_town(world, break_tid)
            .or_else(|| world.title(break_tid).and_then(|t| t.town_id));
        let local_leader = pick_loyal_recipient(world, holder_id, break_tid, b_town).or_else(|| {
            b_town.and_then(|tid| {
                world.town(tid).and_then(|tw| {
                    tw.residents.iter().copied().find(|&pid| {
                        pid != holder_id
                            && !is_sitting_ruler(world, pid)
                            && world.person(pid).is_some_and(|p| {
                                p.alive && p.age >= 16 && !crate::people::is_imprisoned(world, pid)
                            })
                    })
                })
            })
        });
        if let Some(new_lord) = local_leader {
            if grant_title(world, break_tid, new_lord).is_ok() {
                // Also transfer any subordinate baronies inside this breaking-away Duchy/Kingdom
                // that were still held by the fallen Emperor so there is no awkward cross-ownership
                let inner_baronies: Vec<TitleId> = world
                    .titles
                    .iter()
                    .filter(|t| {
                        t.dissolved_year.is_none()
                            && t.id != break_tid
                            && t.holder == Some(holder_id)
                            && title_is_under_or_eq(world, t.id, break_tid)
                    })
                    .map(|t| t.id)
                    .collect();
                for ib in inner_baronies {
                    let _ = grant_title(world, ib, new_lord);
                }
                distinct_successors += 1;
            }
        }
    }

    reconcile_all_titles(world);

    crate::chronicle::log_chronicle(
        world,
        ChronicleCategory::Politics,
        true,
        format!(
            "{} yielded to the independence ultimatum — {} broke into {} successor realms",
            world.full_name(holder_id),
            emp_name,
            distinct_successors.saturating_add(1)
        ),
        format!(
            "Unable to hold {} (decadence {}%, legitimacy {}%), the crown conceded orderly independence to {}.",
            emp_name, dec, leg, coalition_label
        ),
        cap_opt,
        tile,
        vec![holder_id],
        Some(ultimatum_cid),
    );
    true
}

/// Organic AI Domain Limit grants, De Jure Duchy creation, and Vassal Kingdom creation.
fn ai_manage_domain_and_feudal_tiers(
    world: &mut SimWorld,
    realm_id: TitleId,
    holder_id: PersonId,
) {
    let cap_opt = realm_capital_town(world, realm_id);
    let limit = domain_limit(world, holder_id);
    let mut owned_baronies = domain_baronies(world, holder_id);

    // 1. Grant surplus non-capital baronies when above Domain Limit
    if owned_baronies.len() > limit {
        // Keep capital barony first
        owned_baronies.retain(|&bid| world.title(bid).and_then(|t| t.town_id) != cap_opt);
        let excess = domain_baronies(world, holder_id).len().saturating_sub(limit);
        for bid in owned_baronies.into_iter().take(excess) {
            let town_id = world.title(bid).and_then(|t| t.town_id);
            if let Some(recipient) = pick_loyal_recipient(world, holder_id, realm_id, town_id) {
                if grant_title(world, bid, recipient).is_ok() {
                    let year = world.clock.year;
                    if let Some(t) = world.title_mut(bid) {
                        t.fealty_sworn_year = Some(year);
                    }
                    if let Some(tid) = town_id {
                        world.town_locks.stamp_fealty_lock(
                            tid,
                            realm_id,
                            year,
                            crate::types::TOWN_FEALTY_LOCK_YEARS,
                        );
                    }
                    crate::people::add_opinion_modifier(
                        world,
                        recipient,
                        holder_id,
                        "Granted me a holding".to_string(),
                        35,
                        Some(20),
                    );
                }
            }
        }
    }

    // 2. Organic De Jure Duchy creation when Kingdom/Empire holds >= 3 towns & >= 2 non-capital
    //    towns not yet organized into a Duchy
    let tier = world.title(realm_id).map(|t| t.tier).unwrap_or(TitleTier::Barony);
    let all_towns = realm_towns(world, realm_id);
    let cap_knows_feudal = cap_opt
        .and_then(|cid| world.town(cid))
        .is_some_and(|tw| {
            tw.known_techs.contains(&TechId::FeudalHeraldry)
                || tw.known_techs.contains(&TechId::LegalCodes)
                || world.clock.year >= 25
        });

    if tier >= TitleTier::Kingdom && all_towns.len() >= 3 && cap_knows_feudal {
        let unduchied: Vec<TownId> = all_towns
            .iter()
            .copied()
            .filter(|&tid| {
                Some(tid) != cap_opt
                    && world.town(tid).is_some_and(|tw| {
                        let b = tw.barony_title;
                        let parent_tier = world
                            .title(b)
                            .and_then(|bt| bt.de_facto_liege)
                            .and_then(|l| world.title(l))
                            .map(|lt| lt.tier);
                        parent_tier != Some(TitleTier::Duchy)
                    })
            })
            .collect();

        if unduchied.len() >= 2 {
            // Pair the 2 closest unduchied towns into a cohesive De Jure Duchy
            let first = unduchied[0];
            let first_pos = world.town(first).map(|t| t.center).unwrap_or((0, 0));
            let mut rest: Vec<TownId> = unduchied[1..].to_vec();
            rest.sort_by_key(|&tid| {
                let p = world.town(tid).map(|t| t.center).unwrap_or((0, 0));
                let dx = p.0 as i32 - first_pos.0 as i32;
                let dy = p.1 as i32 - first_pos.1 as i32;
                (dx * dx + dy * dy, tid.0)
            });
            let mut duchy_towns = vec![first, rest[0]];
            if rest.len() >= 2 && all_towns.len() >= 5 {
                duchy_towns.push(rest[1]);
            }
            // Prefer an existing vassal holder of one of these towns, or a loyal noble
            let existing_vassal = duchy_towns.iter().find_map(|&tid| {
                let b = world.town(tid)?.barony_title;
                let h = world.title(b)?.holder?;
                if h != holder_id && world.person(h).is_some_and(|p| p.alive && p.age >= 16) {
                    Some(h)
                } else {
                    None
                }
            });
            let recipient = existing_vassal
                .or_else(|| pick_loyal_recipient(world, holder_id, realm_id, Some(first)));
            if let Some(rec) = recipient {
                let _ = create_and_grant_duchy(world, holder_id, &duchy_towns, rec);
            }
        }
    }

    // 3. Organic Vassal Kingdom creation for Empires with >= 6 towns & >= 2 direct vassal Duchies
    if tier == TitleTier::Empire && all_towns.len() >= 6 {
        let direct_duchies: Vec<TitleId> = direct_vassal_titles(world, realm_id)
            .into_iter()
            .filter(|&did| {
                world
                    .title(did)
                    .is_some_and(|d| d.tier == TitleTier::Duchy && d.holder != Some(holder_id))
            })
            .collect();
        if direct_duchies.len() >= 2 {
            let chosen = &direct_duchies[..2];
            if let Some(rec) = world.title(chosen[0]).and_then(|d| d.holder) {
                if world.person(rec).is_some_and(|p| p.alive && p.age >= 16) {
                    let _ = create_and_grant_vassal_kingdom(world, holder_id, chosen, rec);
                }
            }
        }
    }
}

/// Picks a loyal unlanded adult candidate (kin, knight, councillor, or local notable) to receive a title.
pub fn pick_loyal_recipient(
    world: &SimWorld,
    grantor: PersonId,
    realm_id: TitleId,
    preferred_town: Option<TownId>,
) -> Option<PersonId> {
    let grantor_house = world.person(grantor).map(|p| p.house_id);
    let mut search_towns = Vec::new();
    if let Some(t) = preferred_town {
        search_towns.push(t);
    }
    for tid in realm_towns(world, realm_id) {
        if !search_towns.contains(&tid) {
            search_towns.push(tid);
        }
    }

    let mut best: Option<PersonId> = None;
    let mut best_score = i32::MIN;
    for tid in search_towns {
        let Some(town) = world.town(tid) else {
            continue;
        };
        for &pid in &town.residents {
            if pid == grantor || is_sitting_ruler(world, pid) {
                continue;
            }
            let Some(p) = world.person(pid) else {
                continue;
            };
            if !p.alive
                || p.age < 16
                || p.traitor_revocation_cause
                || crate::people::is_imprisoned(world, pid)
                || matches!(p.activity, ActivityMode::WildernessExile { .. })
            {
                continue;
            }
            let op = crate::people::compute_opinion_breakdown(world, pid, grantor).total as i32;
            let mut score = op + (p.skills.leadership as i32) + (p.skills.diplomacy as i32);
            if Some(p.house_id) == grantor_house {
                score += 40;
            }
            if p.is_knight || matches!(p.role, SocialRole::LandedNoble { .. }) {
                score += 30;
            }
            if p.traits.contains(&Trait::Content) || p.traits.contains(&Trait::Honest) {
                score += 18;
            }
            if matches!(
                p.relations.get(&grantor),
                Some(RelationshipKind::Friend | RelationshipKind::BestFriend)
            ) {
                score += 35;
            }
            if score > best_score {
                best_score = score;
                best = Some(pid);
            }
        }
    }
    best
}
