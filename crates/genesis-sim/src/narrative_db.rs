//! Wave 6B Narrative DB: Valve-style apophenia phrasing, StU 64-bit surprise tracker,
//! human-readable `NotableMemoryBank` labels, and Auto-Named Ages.

use crate::types::{
    ChronicleCategory, ClimateCycle, Era, GovernmentForm, MemoryGroup, NotableMemoryBank,
    ShockCard, StrugglePhase, TimedMemory, TitleTier,
};
use crate::world::SimWorld;

/// Records a 64-bit State-of-the-Universe (StU) surprise/turning-point bit.
/// Always keeps `turning_point_count == seen_bits.count_ones()` and returns `true` iff newly set.
pub fn record_stu_bit(world: &mut SimWorld, bit: u8) -> bool {
    if bit >= 64 {
        world.stu_tracker.turning_point_count = world.stu_tracker.seen_bits.count_ones();
        return false;
    }
    let mask = 1u64 << bit;
    let is_new = (world.stu_tracker.seen_bits & mask) == 0;
    world.stu_tracker.seen_bits |= mask;
    world.stu_tracker.turning_point_count = world.stu_tracker.seen_bits.count_ones();
    is_new
}

/// Converts any legacy/internal memory tag (e.g. `"arc_BorderWarden_0"`, `"shock_RedDeath_7"`,
/// `"lost_home"`) into a crisp, human-readable title-cased label.
pub fn humanize_memory_tag(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "Notable Event".to_string();
    }

    // Map known internal prefixes cleanly.
    if let Some(rest) = trimmed.strip_prefix("shock_") {
        if rest.starts_with("VolcanicWinter") {
            return "Volcanic Winter".to_string();
        }
        if rest.starts_with("RedDeath") {
            return "The Red Death".to_string();
        }
        if rest.starts_with("GreatSteppeHorde") {
            return "Great Steppe Horde".to_string();
        }
        if rest.starts_with("SchismCouncil") {
            return "Great Schism Council".to_string();
        }
    }
    if let Some(rest) = trimmed.strip_prefix("arc_") {
        if rest.starts_with("ExiledPretender") {
            return "Exiled Claim".to_string();
        }
        if rest.starts_with("MasterDefection") {
            return "Master's Departure".to_string();
        }
        if rest.starts_with("BloodFeud") {
            return "Blood Feud".to_string();
        }
        if rest.starts_with("ProphetSchism") {
            return "Prophet's Reform".to_string();
        }
        if rest.starts_with("MerchantMonopolist") {
            return "Trade Syndicate".to_string();
        }
        if rest.starts_with("BorderWarden") {
            return "Border Heroism".to_string();
        }
        if rest.starts_with("PeasantTribune") {
            return "Peasant Charter".to_string();
        }
        if rest.starts_with("LostHeirloomQuest") {
            return "Lost Heirloom".to_string();
        }
    }

    // If it contains no underscores, it is already a clean human label.
    if !trimmed.contains('_') {
        return trimmed.to_string();
    }

    // Generic snake_case / CamelCase fallback: strip trailing numeric IDs and Title Case words.
    let mut words: Vec<String> = Vec::new();
    for part in trimmed.split('_') {
        if part.is_empty() || part.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if matches!(part, "arc" | "shock" | "mem") {
            continue;
        }
        let mut current = String::new();
        for ch in part.chars() {
            if ch.is_ascii_uppercase() && !current.is_empty() {
                words.push(current);
                current = String::new();
            }
            current.push(ch);
        }
        if !current.is_empty() {
            let mut chars = current.chars();
            if let Some(first) = chars.next() {
                let cap = format!("{}{}", first.to_ascii_uppercase(), chars.as_str());
                words.push(cap);
            }
        }
    }
    if words.is_empty() {
        "Notable Event".to_string()
    } else {
        words.join(" ")
    }
}

/// Pushes a notable memory into the character's `NotableMemoryBank`, normalizing raw internal tags
/// into crisp human labels and strictly capping `personal <= 6` and `world <= 6` by `(weight, year)`.
pub fn push_notable_memory(bank: &mut NotableMemoryBank, mut mem: TimedMemory) {
    mem.tag = humanize_memory_tag(&mem.tag);
    let slot = match mem.group {
        MemoryGroup::Personal => &mut bank.personal,
        MemoryGroup::World => &mut bank.world,
    };

    // Deduplicate by human tag + same year, keeping the stronger or newer entry.
    if let Some(existing) = slot.iter_mut().find(|m| m.tag == mem.tag && m.year == mem.year) {
        if (mem.weight, mem.year) >= (existing.weight, existing.year) {
            *existing = mem;
        }
    } else {
        slot.push(mem);
    }

    // Keep highest (weight, year) first and truncate strictly to 6.
    if slot.len() > 6 {
        slot.sort_by(|a, b| {
            b.weight
                .cmp(&a.weight)
                .then_with(|| b.year.cmp(&a.year))
                .then_with(|| a.tag.cmp(&b.tag))
        });
        slot.truncate(6);
    }
}

/// Weaves atmospheric, context-sensitive Valve-style apophenia phrasing around `base_why`,
/// strictly stripping any leading `"Why: "` prefix so UI never renders `"Why: Why: "`.
pub fn format_apophenia_why(
    world: &SimWorld,
    category: ChronicleCategory,
    base_why: String,
) -> String {
    let mut trimmed = base_why.trim();
    while let Some(rest) = trimmed
        .strip_prefix("Why: ")
        .or_else(|| trimmed.strip_prefix("why: "))
        .or_else(|| trimmed.strip_prefix("Why:"))
        .or_else(|| trimmed.strip_prefix("why:"))
    {
        trimmed = rest.trim_start();
    }

    let core = if trimmed.is_empty() {
        "Shifting fortunes across the realm forced a decisive turn.".to_string()
    } else {
        trimmed.to_string()
    };

    // Pick at most one atmospheric resonance clause grounded in live world state.
    let atmospheric: Option<String> = if let Some(shock) = world.director.active_shocks.first() {
        let clause = match shock.card {
            ShockCard::VolcanicWinter => "under ash-chilled skies",
            ShockCard::RedDeath => "amid the shadow of the Red Death",
            ShockCard::GreatSteppeHorde => "as steppe war-banners darkened the horizon",
            ShockCard::SchismCouncil => "while rival prelates tore at the church",
        };
        if !core
            .to_ascii_lowercase()
            .contains(&shock.card.label().to_ascii_lowercase())
        {
            Some(clause.to_string())
        } else {
            None
        }
    } else if let Some(struggle) = world
        .struggles
        .iter()
        .find(|s| s.phase != StrugglePhase::Ended)
    {
        match category {
            ChronicleCategory::War | ChronicleCategory::Politics | ChronicleCategory::Faith => {
                if !core.contains(&struggle.name) {
                    Some(format!("as the {} weighed on every court", struggle.name))
                } else {
                    None
                }
            }
            _ => None,
        }
    } else {
        match (category, world.climate.cycle) {
            (ChronicleCategory::Economy | ChronicleCategory::Climate, ClimateCycle::LittleIceAge) => {
                Some("during a season of biting frost".to_string())
            }
            (ChronicleCategory::Economy | ChronicleCategory::Climate, ClimateCycle::GreatDrought) => {
                Some("beneath parched and unforgiving skies".to_string())
            }
            (ChronicleCategory::War, _) if world.active_wars.len() >= 2 => {
                Some("as flames of war spread across neighbouring marches".to_string())
            }
            (ChronicleCategory::Faith, _)
                if world.faiths.iter().any(|f| f.clerical_decadence >= 50) =>
            {
                Some("amid murmurs against clerical excess".to_string())
            }
            _ => None,
        }
    };

    match atmospheric {
        Some(clause) => {
            if let Some(without_period) = core.strip_suffix('.') {
                format!("{}, {}.", without_period, clause)
            } else {
                format!("{} ({}).", core, clause)
            }
        }
        None => core,
    }
}

/// Suggests an evocative, non-repeating Auto-Named Age title grounded in the current
/// world state (active shocks, struggles, climate, dominant government/era, and realm).
pub fn suggest_age_name(world: &SimWorld) -> String {
    let unseen = |name: &str| !world.seen_ages.contains(name);

    // 1. Active Black Swan shocks take narrative precedence.
    if let Some(shock) = world.director.active_shocks.first() {
        let candidate = match shock.card {
            ShockCard::VolcanicWinter => "Age of Ash and Frost",
            ShockCard::RedDeath => "Age of the Crimson Pall",
            ShockCard::GreatSteppeHorde => "Age of Thundering Hooves",
            ShockCard::SchismCouncil => "Age of Sundered Croziers",
        };
        if unseen(candidate) {
            return candidate.to_string();
        }
    }

    // 2. Climate extremes and active epidemics.
    if world.climate.cycle == ClimateCycle::LittleIceAge && unseen("Age of the Long Winter") {
        return "Age of the Long Winter".to_string();
    }
    if world.climate.cycle == ClimateCycle::GreatDrought && unseen("Age of Cracked Earth") {
        return "Age of Cracked Earth".to_string();
    }
    if world.plagues.iter().any(|p| p.active && p.total_deaths >= 15)
        && unseen("Age of Quarantine and Bells")
    {
        return "Age of Quarantine and Bells".to_string();
    }

    // 3. Active Regional Struggles.
    if let Some(struggle) = world
        .struggles
        .iter()
        .find(|s| s.phase != StrugglePhase::Ended)
    {
        let candidate = match struggle.phase {
            StrugglePhase::Hostility => format!("Age of the {} Wars", struggle.name),
            StrugglePhase::Conciliation => format!("Age of the {} Concord", struggle.name),
            _ => format!("Age of the {}", struggle.name),
        };
        if unseen(&candidate) {
            return candidate;
        }
    }

    // 4. Era & dominant polity flavor.
    let highest_era = world.highest_era();
    let has_empire = world
        .titles
        .iter()
        .any(|t| t.dissolved_year.is_none() && t.tier == TitleTier::Empire);
    let has_republic = world.titles.iter().any(|t| {
        t.dissolved_year.is_none()
            && t.de_facto_liege.is_none()
            && matches!(
                t.government,
                GovernmentForm::MaritimeRepublic | GovernmentForm::FreeCharteredCity
            )
    });
    let has_commune = world.titles.iter().any(|t| {
        t.dissolved_year.is_none()
            && t.de_facto_liege.is_none()
            && t.government == GovernmentForm::PeasantCommune
    });

    let era_candidates: &[&str] = if has_empire {
        &["Age of Imperial Banners", "Age of the Grand Crown"]
    } else if has_commune {
        &["Age of the Free Commons", "Age of Rising Hearths"]
    } else if has_republic {
        &["Age of Merchant Fleets", "Age of Chartered Harbours"]
    } else {
        match highest_era {
            Era::Era1 => &["Age of First Hearths", "Age of River Pioneers"],
            Era::Era2 => &["Age of Timber and Iron", "Age of Rival Barons"],
            Era::Era3 => &["Age of Guilds and Stone", "Age of Cathedrals"],
            Era::Era4 => &["Age of Sails and Ink", "Age of the Renaissance"],
            Era::Era5 => &["Age of Bastions and Powder", "Age of Broadsides"],
            Era::Era6 => &["Age of Reason and Law", "Age of the Enlightenment"],
        }
    };

    for &cand in era_candidates {
        if unseen(cand) {
            return cand.to_string();
        }
    }

    // 5. Fallback anchored to the dominant realm or century so it is always unique.
    if let Some(dominant) = world
        .titles
        .iter()
        .filter(|t| t.dissolved_year.is_none() && t.de_facto_liege.is_none())
        .max_by_key(|t| (t.tier, std::cmp::Reverse(t.id.0)))
    {
        let cand = format!("Age of {}", dominant.name);
        if unseen(&cand) {
            return cand;
        }
    }

    let century = (world.clock.year.saturating_sub(1) / 100) + 1;
    format!(
        "Age of the {} Century",
        crate::types::text::roman_numeral(century)
    )
}
