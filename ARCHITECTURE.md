# Genesis: Civilisation Simulator — Architecture Guide

`genesis-sim` is a deterministic, individual-agent **Villager Life × Crusader Kings III** civilization simulator written in pure Rust.

## 1. Workspace Layout

| Crate | Path | Responsibility |
| :--- | :--- | :--- |
| **`genesis-sim`** | `crates/genesis-sim/` | Headless deterministic simulation core: worldgen, topology/pathfinding, closed-system demography, economy & double-entry ledger, warfare/sieges/maritime, feudal titles & politics, cultures/faiths/tech, diplomacy/intrigue/mysticism, Story Engine, save/load, and 92 forbidden-invariant diagnostics. |
| **`genesis-art`** | `crates/genesis-art/` | Procedural pixel-art rendering engine, biome/material-culture sprites (`BannerShape`, `SailStyle`, `PlazaPropStyle`, `ClothingStyle`, `HeadwearStyle`), layered cultural portraits, curved wall rendering, and map overlays. |
| **`genesis-app`** | `crates/genesis-app/` | Desktop observer & inhabit client built on `eframe`/`egui`: TopBar, Chronicle & Living History modal, Town/Character/Culture/Faith/Guild/Domicile/SpyNetwork/Camp/TradePost/Scheme inspectors, visual `egui::Painter` Dynasty Pedigree Tree, interactive Pinboard, and God/Inhabit controls. |

## 2. Determinism & Engineering Rules

- **Strict determinism:** Zero `HashMap` / `HashSet` in `crates/genesis-sim/src/`; all associative state uses `BTreeMap` / `BTreeSet` and a seeded deterministic PRNG (`world.rng`).
- **Bit-exact save/load & visual separation:** `step_visual_kinematics` never mutates canonical simulation state (`SimWorld::state_hash()`).
- **UI hygiene:** Zero raw `{:?}` debug enum formatting leaks in `crates/genesis-app/src/`.
- **Single-coin conservation:** Every coin in circulation (town treasuries, person wealth, guilds, holy orders, camps, domiciles, caravans, faith treasuries, ruins, and `Town::rebel_war_chest`) is tracked against `economy_ledger.total_minted_gold - total_destroyed_gold` with `0g` drift.

## 3. Tick Hierarchy (`crates/genesis-sim/src/world.rs`)

- **Day (`step_day_internal`):**
  - Economy production, spoilage, wages, dynamic prices, and trade (`economy.rs`, `trade.rs`).
  - Demography, health/mortality, famine starvation, winter exposure, dehydration, and severe-famine labor pivots (`demography.rs`).
  - Individual villager schedules, utility AI, and cross-bank deduplicated memories (`people.rs`).
  - Field travel, overland A* routing, caravans, scouts, envoys, refugees, and empty camp pruning (`travel.rs`, `politics.rs::prune_empty_landless_camps`).
  - Warfare, multi-phase battles, sieges, rally cooldowns, and maritime navigation/blockades (`war.rs`, `siege.rs`, `maritime.rs`).
  - Plague propagation & mortality (`plague.rs`).
- **Season (`step_season_internal`):**
  - Fiscal loop, double-entry `TownLedger`, household market baskets, and expanding town walls (`economy.rs`, `buildings.rs`).
  - Natural revolt pressure, `pacification_dread` Spring decay, `rebel_organization`, and conserved `rebel_war_chest` (`politics.rs::step_season_revolt_pressure`).
  - Title reconciliation, vassal/realm politics, and `PeasantCommune` fragility (`politics.rs`, `titles.rs`).
  - Active `SpyNetwork` covert operations (Sabotage, Steal Tech, Uncover Secret/Scheme, Siphon Intel) and diplomatic plays (`intrigue.rs`, `diplomacy.rs`).
  - Seasonal labor board, wage-magnet migration, and refugee exodus (`demography.rs`).
- **Year (`step_year_internal`):**
  - Coming-of-age, marriages, logistic births, and age-pyramid evolution (`demography.rs`).
  - Ecology, timber thinning, soil fatigue, and post-Y25 devastated town ruin decay (`buildings.rs`).
  - Cultural divergence/hybridization, phonetic dialect naming, antagonistic-tradition reconciliation, unique `head_of_faith` reconciliation, and carrier-driven tech diffusion (`culture_faith.rs`, `tech.rs`).
  - Story Engine progression (`director.rs`, `arcs.rs`, `struggles.rs`).
  - Final title/ruler reconciliation (`chronicle.rs::step_year_history` -> `titles::reconcile_all_titles`).

## 4. Core Subsystems

### Closed-System Demographic Thermostat
- Viable staggered Year-0 founder populations (16–18 for connected basin camps, 24 for isolated islands/passes; `initial_year0_population` strictly conserved with zero external reseeding).
- Rescaled `SettlementStage::from_pop`: `0..=26 Camp`, `27..=44 Hamlet`, `45..=79 Village`, `80..=139 Town`, `140..=219 City`, `220+ Metropolis`.
- Dynamic carrying capacity (`housing_slots`, `sustainable_food_ema`, `crowding_bp`), 64-strain plague immunity (`Person::immune_strains_mask`), and `EconomicMigrant` / `RefugeeExodus` population redistribution.

### Story Engine (`director.rs`, `arcs.rs`, `struggles.rs`, `narrative_db.rs`)
- **Historical Director:** Paced historical black-swan shocks with cooldowns (`DirectorPacing::{Calm, Normal, Dramatic}`).
- **Personal Story Arcs:** Character-driven arcs bound to living actors and towns with `CoreMemory` / `personal` / `world` memory banks (deduplicated cross-bank via `people::push_unique_memory`).
- **Regional Struggles:** `Hostility` (hegemony, prestige, legitimacy, border claims, dread), `Conciliation` (+20 goodwill, trade partnerships, unrest relief), and `Exhaustion` (15-year truce, -40 war exhaustion, customary liberties), each logged to `struggle.event_log` and the Chronicle.

### Natural Revolt Cooldown & Government Forms
- `Town::{pacification_dread, rebel_organization, rebel_war_chest}` govern Simmering Resistance, Bread Riots, and Armed Uprisings; high dread suppresses repeat riots, decays `-5` every Spring, and drops `-55%` on ruler death / major crown defeat.
- `GovernmentForm::tier_prefix(tier)` gives all 8 government forms distinct Barony/Duchy/Kingdom/Empire titles (`Khaganate`, `Thalassocracy`, `Holy Dominion`, `Grand Commune`, `Great Clan Union`, `Commonwealth`, etc.).
- Severe imperial decadence/legitimacy collapse triggers a named **Multi-Vassal Independence Ultimatum** instead of instant realm erasure.
- `CulturalTradition::are_antagonistic` prevents incoherent pairs (e.g., `MaritimeBanking` + `SteppeHorsemanship`, `SacredLiturgies` + `HighlandRaiding`).

## 5. Verification & 92 Forbidden Invariants (`crates/genesis-sim/src/diagnostics.rs`)

`SimWorld::run_diagnostics()` evaluates **92 forbidden invariants** that must all equal `0`, covering:
- **Spatial & Navigation:** `water_walking_entities`, `ships_blocked_by_islands`, `landlocked_trade_ports`, `puddle_fishing_camps`, `wall_on_mythic_site`, `landmark_mythic_or_wall_overlap`, `refugee_or_defector_water_walking`.
- **Economy & Conservation:** `gold_conservation_drift`, `domicile_gold_conservation`, `closed_population_violations`, `orphaned_wanderer_or_refugee`, `zero_cargo_outbound_caravans`, `iron_producer_no_iron_bug`, `indebted_town_booming`.
- **Feudal & Diplomatic Integrity:** `headless_realms`, `dual_capital_rulers`, `duplicate_title_rulers`, `ruler_living_outside_ruled_realm`, `fracture_orphaned_vassal_or_army`, `hostage_outside_captor_realm`, `outlaw_owned_properties`, `commoner_royal_alliances`, `disconnected_peace_annexation`, `persistent_inland_exclaves`.
- **Faith, Culture & Narrative Coherence:** `shared_head_of_faith_or_antagonistic_traditions`, `duplicate_hybrid_traditions`, `dangling_arc_actor_or_town`, `dangling_struggle_or_shock_ref`, `memory_bank_slot_overflow`, `stu_tracker_count_desync`, `timelapse_frame_monotonic`.

Run the release verification suite on Windows PowerShell:

```powershell
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p genesis-art --release
cargo test -p genesis-sim --lib --release
cargo test -p genesis-sim --test wave1_to_4_regressions --release
cargo test -p genesis-sim --test wave5_tdd_blind_suite --release
cargo test -p genesis-sim --test wave6_tdd_blind_suite --release
cargo test -p genesis-sim --test sim_invariants sim_500yr_grand_millennium_stress --release -- --nocapture
cargo test -p genesis-sim --test sim_invariants --release -- --skip sim_500yr_grand_millennium_stress
cargo build --release -p genesis-app
```
