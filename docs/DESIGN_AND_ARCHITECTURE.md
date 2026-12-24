# Genesis: Civilisation Simulator (Rust) — Authoritative Design & Systems Architecture

> **Status:** Locked Phase 1 Master Specification (`C:\Users\USER\.gemini\antigravity\scratch\genesis-sim\docs\DESIGN_AND_ARCHITECTURE.md`)  
> **Primary Target:** Native Windows Desktop (`.exe` via `x86_64-pc-windows-gnullvm`), WASM-viable (`wasm32-unknown-unknown`)  
> **Provenance:** Synthesizes **all** user design sources without omission:
> 1. User's 7 North-Star Vision Answers & Sprints 0–6.5 (`share.gemini.google/WPdar6bgkKe5`, 43 turns) + `ck3_villager_life_gap_analysis.md`
> 2. Sprints 4.5–14 Evolution Log (50-page Unity Spark PDF + `genesis_analysis.md` + `crown-and-hearth` TypeScript prototype schemas)
> 3. Sprints 18–25 Complete Build & Verification Log (44-page Unity Spark PDF)
> 4. All 12 Reference Screenshots of Genesis + `genesis_qa_playtest_report.md` (146+ simulated years, 18 live-QA bugs)
> 5. Deep Architectural & Emergent Simulation Synthesis (5 Foundational Refactors, 7 Structural Upgrades, 4 Living Soul Layers)
> 6. DevOps Verified Rust Toolchain & Graphics/UI Stack (`#8`)

---

## 1. Executive Vision & Core Design Pillars

**North-Star Identity:**  
> *A Grand-Yet-Intimate Living Medieval Sandbox where you play as a Watchful God who can seamlessly **"Inhabit Any Soul"** at any moment — stepping into a penniless apprentice, master smith, caravan merchant, mercenary captain, scheming duke, high priest, or emperor to make Crusader Kings 3 decisions, then ascending back to God Mode to watch genuine causal history unfold across continents and centuries.*

### Non-Negotiable Principles
1. **True Causal Emergence (Zero Fake Scripts, Zero Synthetic Rails):** System A's physical output is System B's input, all reading from shared ground truth. Drought empties real granaries → hungry townsfolk riot → unpaid mercenaries mutiny → ambitious claimants seize the chaos. Zero hard-coded 12-year frontier timers, zero flat 45-gold noble cutoffs, zero global magic birth faucets, zero post-facto "undo" audits masking broken callers.
2. **Single-Source-of-Truth Graphs (Bug Prevention By Construction):** Titles, vassalage, social roles, activity modes, wars, truces, and era requirements each live in **one** normalized graph/enum. Contradictions observed in Unity Spark (`monarch as own vassal`, `Crown Domain + Vassal`, `truce + active war`, `slain + captured`, `Archon given Noble bar`, `[BOOM]` during siege) become structurally unrepresentable.
3. **Unified `1x–100x` Simulation Math:** Historical production, consumption, construction, trade, diplomacy, warfare, and demography execute on an identical deterministic discrete schedule at `1x`, `2x`, `5x`, `10x`, `100x`, and headless `cargo test --release`. Visual pixel villagers *enact* their assigned state smoothly at `60 FPS` without altering simulation math.
4. **Full Upfront Depth + Width:** Full Sprint 1–25 parity AND every deep simulation pillar (Power Blocs, Closed-Loop 15-Commodity Economy & Conserved Coin, 3-Pillar Armies & 2-Phase Battles, Persistent Fleets, Delayed Information & Rumor Chains, Wards/Hostages/House Memory/Refugee Brain Drain, Dark Age Tech Regression, Historical Ruins, 16-Axis Macro AI, Peacetime Gatherings, Named History & Epitaphs) baked cleanly into the core architecture from Day 1.
5. **Visual Fidelity + Responsive Clarity:** Faithful elevation of all 12 reference screenshots — crisp 16×16 top-down pixel art, Street ↔ Town ↔ Grand Strategy Atlas semantic zoom, warm circular night torchlight, season-accurate weather, glowing Mythic Sites, siege engines & harbor blockade chains, dark slate-navy `#1B202D` / antique gold `#D4A84B` CK3 HUD — upgraded with crisp legible UI typography (eliminating `2/3/5/8` and `C/D/G/B` pixel-font blur), high-contrast palette luminance (`>= 0.35`), and responsive zero-collision `egui` layout.

### Target Performance & Quality Benchmarks
| Metric | Target | Notes |
| :--- | :--- | :--- |
| **200-Year Headless Sim (`cargo test --release`)** | **`< 5.0 s`** *(stretch `< 1.5 s`)* | 500–1,500+ pop across all presets, 0 panics, 0 invariant failures |
| **Live Desktop FPS (`1x–100x`)** | **Locked `60 FPS`** (`< 16.6 ms/frame`) | Sim step budget `< 4 ms/frame` at `100x`; zero GC pauses, zero `180–400 ms` hitches |
| **Save → Reload → Resume 10 Years** | **Bit-Exact (`0` diffs, `0` metadata loss)** | Preserves exact RNG state, preset name, milestones, wars, auto-slow, memories, secrets, hooks, chronicles |
| **All Diagnostic Forbidden Counters** | **`== 0` across all 31 invariants** | Verified across 200-year runs on multiple geography presets + immediate post-load (tick 0) |
| **Incremental Windows Rebuild** | **`< 6 s`** | Verified `4.14 s` incremental build on local hardware (`C:\` disk budget `<= 1.2 GB` target dir) |

---

## 2. Verified Rust Toolchain & Cargo Workspace Architecture

### 2.1 Verified Windows Toolchain Contract (From `@devops` `#8`)
- **Compiler:** Rust `1.100.1` (`2026-11-25`, `--profile minimal`), `edition = "2021"`
- **Target Triple:** `x86_64-pc-windows-gnullvm` (configured as default in `C:\Users\USER\.cargo\config.toml`)
- **Linker / Archiver:** Pruned LLVM-MinGW 23.1.8 UCRT (`clang` + `lld` + `llvm-ar`) at `C:\Users\USER\AppData\Local\Programs\llvm-mingw` *(kept off `PATH` intentionally so host proc-macros/build-scripts use `rust-mingw` cleanly while target builds link via `lld`)*
- **Exact PowerShell Invocation (for ALL workers):**
  ```powershell
  $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"; cargo test --workspace
  $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"; cargo build --release -p genesis-app
  ```
- **Binary Output Paths:** `target\x86_64-pc-windows-gnullvm\{debug,release}\genesis-app.exe`
- **WASM Viability:** `crates/genesis-sim` and `crates/genesis-art` have **zero** OS/Win32/GPU/threading dependencies (`std` only, deterministic `BTreeMap`/`Vec`, no `std::time::Instant` inside simulation logic). `crates/genesis-app` uses `eframe 0.31` (`glow`), which compiles directly to WebGL2 on `wasm32-unknown-unknown`.

### 2.2 Workspace `Cargo.toml` & Disk/Speed Guardrails (`C:\` has ~4.6 GB free)
All crates share ONE workspace `/target` directory and use the verified lean crate set (already cached in `~/.cargo/registry`):

```toml
[workspace]
resolver = "2"
members = [
    "crates/genesis-sim",
    "crates/genesis-art",
    "crates/genesis-app",
]

[workspace.package]
version = "0.1.0"
edition = "2021"
license = "MIT"

[workspace.dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
bincode = "1.3"
png = "0.17"
eframe = { version = "0.31", default-features = false, features = ["default_fonts", "glow"] }
egui = "0.31"

# Mandatory disk & speed profiles (~400 MB target dir instead of ~1.7 GB; 60 FPS even in dev!)
[profile.dev]
debug = "line-tables-only"

[profile.dev.package."*"]
debug = 0
opt-level = 2

[profile.release]
strip = "symbols"
lto = "thin"
opt-level = 3
```

### 2.3 Three-Crate Dependency DAG
```mermaid
flowchart TB
    SIM["crates/genesis-sim\n100% Pure Deterministic Simulation\n(serde, serde_json, bincode)\nZero GPU / Zero Windowing / WASM-ready"]
    ART["crates/genesis-art\nProcedural 16x16 Pixel Atlas + Software Framebuffer\nDynamic Torchlight + Weather + 6 Map Modes + PNG Export\n(genesis-sim, png)"]
    APP["crates/genesis-app\nNative Desktop App (eframe 0.31 glow + egui 0.31)\n60 FPS Nearest-Neighbor Canvas + Full Responsive CK3 HUD\n(genesis-sim, genesis-art, eframe, egui, serde_json)"]

    SIM --> ART
    SIM --> APP
    ART --> APP
```

**Why `eframe 0.31` (`glow`) + Shared RGBA Pixel-Art Framebuffer (`genesis-art`):**
1. **Pixel-Perfect Parity Between Live App & Headless QA:** `genesis-art` renders the exact 16×16 tilemap, buildings, scaffolds, walls/water-gates, villagers with role silhouettes, ships, siege engines, glowing Mythic Sites, realm/vassal borders, 6 map modes, warm night torchlight, and weather into an RGBA pixel buffer. `genesis-app` uploads that buffer via `TextureOptions::NEAREST` onto the GPU (`glow`) at 60 FPS; automated QA tests export the exact same renderer to PNG via `png = "0.17"` for visual inspection!
2. **Dense, Zero-Overlap CK3 UI:** `egui 0.31` provides crisp vector fonts (zero `2/3/5/8` or `C/D/G/B` pixel-font blur), native smooth mousewheel scrolling (eliminating stuck Politics pagination), responsive top bars, non-blocking tooltips strictly layered above panels, modal confirmations, and pannable/zoomable Dynasty Tree vector-plus-portrait canvases.

---

## 3. Architectural Foundations — Eliminating Every Unity Prototype Flaw By Construction

### 3.1 Deterministic Storage, Typed IDs & Zero-Dep PRNG
- **Typed Newtype IDs:** Every entity uses an explicit copyable ID struct (`#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Serialize, Deserialize)]`):
  `PersonId(u32)`, `TownId(u32)`, `TitleId(u32)`, `HouseId(u32)`, `CultureId(u32)`, `FaithId(u32)`, `WarId(u32)`, `ArmyId(u32)`, `ShipId(u32)`, `SiteId(u32)`, `ArtifactId(u32)`, `FactionId(u32)`, `BloodlineId(u32)`, `RuinId(u32)`, `SchemeId(u32)`, `SecretId(u32)`, `HookId(u32)`, `GuildId(u32)`, `OrderId(u32)`, `CampId(u32)`, `PrayerId(u32)`, `BuildingId(u32)`, `PropertyId(u32)`, `ChronicleId(u32)`.
- **Determinism Law:** **NEVER** iterate a `HashMap` or `HashSet` anywhere in `genesis-sim`! All collections use dense `Vec<T>` (indexed by `id.0 as usize`) or `BTreeMap` / `BTreeSet`.
- **Deterministic Serializable PRNG (`SimRng`):** Self-contained `Xoshiro256StarStar` seeded via `SplitMix64(seed)` with `#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]`. Guarantees 100% bit-exact determinism across Windows, Linux, WASM, and `Save → Reload → Resume`.

### 3.2 Single-Source-of-Truth `TitleGraph` (Eliminates QA Bugs 1.2, 1.3, 2.7)
All political hierarchy lives exclusively in `TitleGraph` (`Vec<Title>`). **No** `Person` or `Town` stores cached strings like `vassalOfText`, `liegeTitle`, or `isCrownDomain`!

```rust
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Debug, Serialize, Deserialize)]
pub enum TitleTier { Barony = 1, Duchy = 2, Kingdom = 3, Empire = 4 }

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum GovernmentForm {
    TribalChiefdom,
    FeudalMonarchy,
    MaritimeRepublic,
    FreeCharteredCity,
    Theocracy,
    HighlandClan,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Title {
    pub id: TitleId,
    pub tier: TitleTier,
    pub name: String,
    pub color_idx: u8,                     // Curated high-contrast palette index (luminance >= 0.35)
    pub holder: Option<PersonId>,          // Living ruler; auto-succession ensures living realm NEVER has None
    pub de_facto_liege: Option<TitleId>,   // STRICT: liege.tier > self.tier, acyclic, never Some(self.id)
    pub de_jure_liege: Option<TitleId>,    // Canonical De Jure parent (Duchy -> Kingdom -> Empire)
    pub town_id: Option<TownId>,           // Some(t) iff tier == Barony
    pub capital_town: Option<TownId>,      // Primary capital for Duchy/Kingdom/Empire
    pub government: GovernmentForm,
    pub succession_law: SuccessionLaw,
    pub crown_authority: AuthorityLevel,   // Low / Medium / High
    pub tax_law: ObligationLevel,          // Low / Normal / High
    pub levy_law: ObligationLevel,         // Low / Normal / High
    pub vassal_contract: Option<FeudalContract>, // Some(_) ONLY when de_facto_liege.is_some() && !is_crown_domain
    pub de_jure_drift: Option<DeJureDrift>,// Target crown + 0..35 consecutive years
    pub tenure_years_under_liege: u16,     // Resets to 0 immediately when liege holder dies or changes!
    pub golden_age_years: u16,             // Tracks 20-yr / 5+ town De Jure Empire cementation
    pub de_jure_cemented: bool,
    pub regent: Option<RegencyState>,      // Active whenever holder.age < 16
    pub council: CouncilSeats,             // 5 seats: Marshal, Steward, Spymaster, Chaplain, Chancellor
    pub created_year: u32,
    pub dissolved_year: Option<u32>,
    pub founder_name: String,
    pub peak_towns: u16,
    pub peak_tier: TitleTier,
}
```

**Ironclad Graph Invariants (Enforced inside every `TitleGraph` mutator):**
1. **Strict Acyclic Hierarchy:** `set_liege(child, parent)` panics/rejects unless `parent != child`, `titles[parent].tier > titles[child].tier`, and walking `de_facto_liege` upward never visits `child`. **Zero self-vassals (`self_vassal_titles == 0`).**
2. **Derived Display Titles (Zero Stale Vassal-King Strings):** A character's displayed title (`Emperor`, `King`, `Vassal King`, `Archon`, `High Archon`, `Duke`, `Mayor`, `High Priest`, `Chief`, `Baron`) is computed live from `primary_title(person)` + `top_liege(primary_title)`. On independence, `de_facto_liege = None` immediately updates every UI sheet, banner, and Politics row (`stale_vassal_king_titles == 0`).
3. **Strict Mutual Exclusivity of Crown Domain vs. Vassal (Fixes QA Bug 2.7):**
   - For any town `t` with barony `b` and top realm `top = top_liege(b)`:
     - `is_crown_domain(t) == (b.holder == top.holder)`
     - Whenever `b.holder == top.holder`, `b.de_facto_liege` MUST point directly to `top` (or a Duchy also held by `top.holder`), `b.vassal_contract` MUST be `None`, NO separate Chief/Governor holds `b`, and `t` can **NEVER** join an Independence Faction (`crown_domain_and_vassal_conflict == 0`, `crown_domain_in_faction == 0`).
     - Whenever `b.holder != top.holder`, `b.vassal_contract` MUST be `Some(...)` and `t` is cleanly a Vassal holding!
4. **Canonical Sitting-Ruler Classifier (Fixes QA Bug 1.2):**
   ```rust
   pub fn is_sitting_ruler(&self, person: PersonId) -> bool {
       self.titles.iter().any(|t| t.dissolved_year.is_none() && t.holder == Some(person))
           || self.is_active_regent(person)
           || self.is_head_of_faith(person)
   }
   ```
   Checked **strictly before** occupation (`Trader`, `Smith`, etc.), so sitting Republic **Archons**, **Mayors**, **High Priests**, **Dukes**, **Kings**, and **Emperors** ALWAYS receive the **Ruler Role Bar** (`archon_misclassified_as_noble == 0`).

### 3.3 Mutually Exclusive `SocialRole` + `ActivityMode` State Machine & Atomic `on_person_died` (Eliminates QA Bugs 2.5, 2.6)
Every living person has **EXACTLY ONE** `SocialRole` and **EXACTLY ONE** `ActivityMode` — never a grab-bag of conflicting booleans:

```rust
#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum SocialRole {
    Child,                                 // age < 16; may hold Ward/Apprentice/Hostage link only
    Ruler { primary_title: TitleId },      // Sitting Monarch/Archon/Mayor/Duke/Chief/Baron/Regent
    Clergy { faith: FaithId, is_head: bool }, // Head of Faith, High Priest, Parish Priest, Monk
    LandedNoble { house: HouseId },        // Aristocrat, Knight-Captain, Councillor (owns estates, NEVER tenant labor)
    Burgher { craft: CraftKind, rank: BurgherRank }, // Apprentice/Journeyman/Master/Guildmaster/Merchant
    Commoner { work: CommonerWork },       // Freeholder/Tenant Farmer, Woodcutter, Miner, Fisher, Shepherd, Watchman, Sailor
    ImpoverishedGentry { house: HouseId }, // Ruined noble keeping house name, claims & grudges
    Outcast { kind: OutcastKind },         // Exile, Adventurer, Mercenary, Outlaw/Corsair
}

#[derive(Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum ActivityMode {
    InTown { task: TownTask },             // Sleeping, Working(BuildingId), InspectingEstate, Governing, Studying, Feasting, Idle
    InFieldMission { mission: FieldMission }, // Exploring, Settling, TradeCaravan, Envoy, Delving, Pilgrimage, Tournament
    InArmy { army_id: ArmyId },            // Marching, Camped, Fighting, Besieging, Embarked
    AtSea { ship_id: ShipId },             // Fishing, Trading, Exploring, WarshipPatrol, Blockading, Transporting, Raiding
    WildernessExile { banished_from: TownId, camp_tile: (u16, u16) },
    Imprisoned { captor_town: TownId, captor_realm: TitleId, since_day: u32, ransom_gold: u32 },
    Dead { year: u32, season: Season, cause: DeathCause },
}
```

**Single Transition Functions (Zero Loopholes):**
- `promote_to_ruler_or_noble(world, person, new_role)`: Atomically terminates any tenant lease at another person's workshop (`property.tenants.retain(|&p| p != person)`), removes farm/kiln/tavern worker slots, and transitions `SocialRole`. Thus **NO** `Ruler`, `Clergy`, or `LandedNoble` can ever hold tenant or menial peasant labor (`ruler_or_priest_doing_tenant_labor == 0`), and no 81-year-old noble priest can simultaneously be a tavern tenant mercenary delving adventurer! (Rulers/Nobles/Clergy who want a Mythic Site delved **sponsor** a younger Knight, Scholar, or Adventurer!)
- `banish_person(world, person, from_town)`: Atomically strips local offices/leases, sets `exiled_from = Some(from_town)`, and transitions to `InFieldMission(RefugeJourney)` if a known reachable town exists, OR `WildernessExile` strictly outside `from_town`'s walls (`exiled_inside_banishing_town == 0`).
- `on_person_died(world, person, cause)`: Atomically sets `alive = false`, `activity = ActivityMode::Dead { ... }`, removes `person` from ALL `Army` rosters, ALL `Prisoner` lists (impossible to be slain AND captured/released — `slain_and_captured_same_person == 0`!), ALL `Faction` member lists, ALL `Scheme` actor/agent/target slots, ALL `Council` seats, ALL `Guild`/`Order`/`Camp` memberships, and ALL `Property` tenant/worker slots; executes deterministic **Title & Property Succession** + **Artifact Inheritance** + **Epitaph Generation** + **Deduplicated House Memory**; and if `world.inhabited_person == Some(person)`, pops the **Succession Handoff Modal**!

### 3.4 Single-Source-of-Truth `WarLedger` & `TruceLedger` (Eliminates QA Bugs 1.4, 2.4, 2.9, 2.12)
```rust
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct War {
    pub id: WarId,
    pub name: String,                      // e.g. "The First War of the Fallen Star"
    pub war_type: WarType,                 // Conquest, DeJureReunification, Claimant, Independence, Liberty, RegencyCoup, HolyWar, Coalition, ResourceChokepoint, ColonialIndependence, DebtWar, Raid
    pub attackers: Vec<TitleId>,           // attackers[0] is primary attacker
    pub defenders: Vec<TitleId>,           // defenders[0] is primary defender
    pub attacker_names_snapshot: Vec<String>, // Preserved forever even if realm falls (fixes "lost realm vs lost realm"!)
    pub defender_names_snapshot: Vec<String>,
    pub target_town: Option<TownId>,
    pub claimant: Option<PersonId>,
    pub start_year: u32,
    pub start_season: Season,
    pub war_goal_score: i16,               // -40..=40 (integer, NO float -0!)
    pub occupation_score: i16,             // -60..=60
    pub battle_score: i16,                 // -50..=50
    pub blockade_score: i16,               // -25..=25
    pub prisoner_score: i16,               // -50..=50 (holding enemy ruler/heir)
    pub battles: Vec<BattleRecord>,
    pub occupied_towns: BTreeSet<TownId>,
    pub war_exhaustion_atk: u8,            // 0..=100
    pub war_exhaustion_def: u8,            // 0..=100
    pub end_year: Option<u32>,
    pub outcome: Option<WarOutcome>,
}
```

**Ironclad War/Truce Laws:**
1. **One Pure Integer War Score Function:**
   ```rust
   pub fn score_for(&self, realm: TitleId) -> i32 {
       let raw = (self.war_goal_score as i32 + self.occupation_score as i32
           + self.battle_score as i32 + self.blockade_score as i32 + self.prisoner_score as i32)
           .clamp(-100, 100);
       if self.attackers.contains(&realm) { raw } else { -raw }
   }
   ```
   Every UI view (`Places → Realms`, `Places → Wars`, `Town Banner`, `Town → Politics`, `History → Wars`) reads `War::score_for(realm)`. Because it is `i32`, `-0` is mathematically impossible (`war_score_desync_or_neg_zero == 0`).
2. **Centralized Bidirectional Gate `can_start_or_join_war(realm_a, realm_b, war_type)`:** Checks persistent `TitleId` pairs in `TruceLedger` (never realm names or ruler IDs).
3. **Atomic Mutual Exclusivity of War & Truce:**
   - `start_war()` verifies no active truce (unless defensive/civil/God `Discord`), immediately cancels any `Alliance` / `NonAggression` / `TradeCharter` between belligerents, and removes any overridden truce.
   - `end_war()` atomically moves `War` from `active_wars` to `past_wars`, **immediately lifts every active siege & naval blockade** belonging to `war_id`, returns armies home, cancels expired war-prisoner holds via ransom/release, and registers a binding **12-year `Truce`** between every opposing belligerent pair (`truce_during_active_war == 0`, `active_siege_during_truce == 0`).
   - On **Crown Victory over Independence/Civil Revolt**, `end_war()` atomically executes Sprint 25's **Mandatory Post-Defeat Lockdown**: 12-year truce + imprison rebel leader(s) (`ActivityMode::Imprisoned`) + flag `traitor_revocation_cause = true` + clear out of factions + apply `-40 Independence Desire (12 yrs)`. Imprisoned characters are strictly blocked from factions/wars (`rebel_redeclared_within_12yrs == 0`, `prisoner_started_faction_or_war == 0`).
4. **Deduplicated History & No Bloodless Battles:** `History → Wars` iterates `active_wars` and `past_wars` once per `WarId` using `attacker_names_snapshot` / `defender_names_snapshot`. Battles only record a `BattleRecord` when real clash occurs (`atk_casualties + def_casualties > 0 || prisoners_taken > 0`, `bloodless_battle_logs == 0`).

### 3.5 Unified `1x–100x` Discrete Slot Simulation (Eliminates QA Bug 1.1 & Speed Divergence)
- **Calendar:** `4` Seasons (`Spring`, `Summer`, `Autumn`, `Winter`) × `8` Days/Season = **`32` Days/Year**. Each day has `4` Phases (`Dawn`, `Day`, `Dusk`, `Night`).
- **Discrete Simulation Ticks (Identical at ALL Speeds):**
  - `step_phase()` (`128` calls/yr): Advances field travelers, armies, ships, siege daily drain (on Dawn), villager needs/work slots (so 65–80% of daylight is productive work at `1x` AND `100x`!), battle clashes, dilemma triggers, and visual interpolation anchors.
  - `step_day()` (`32` calls/yr): Town production & consumption ledger, scaffold progress, market pricing, Granary siege store countdown, plague carrier spread, health/mortality, and **amortized bucketed AI** (`town_idx % 8 == day_in_season - 1`) so political/scheme/trade evaluations have **flat $O(1)$ per-day load** with zero burst spikes!
  - `step_season()` (`4` calls/yr): Harvests (Spring–Autumn only; Winter draws from Granaries!), taxes/rents/wages/debt interest, Power Bloc shifts, Faction/Diplomacy updates, Tech experiential progress & diffusion, Climate/Weather transitions (strictly season-matched!), Great Works progress, Peacetime Gatherings.
  - `step_year()` (`1` call/yr): Aging, birth carrying-capacity ticks, Tenure Loyalty (`+1` year), De Jure Drift (`35` yrs), Empire Cementation (`20` yrs), Culture Divergence (`65` yrs) & Hybridization (`45` yrs), Ecological Pressure & Urban Decay → Ruins check, World Omens & Prophecies, Named Age evaluation, Truce expiration.
- **Visual Enactment (Decoupled from Math):** At `1x–5x`, visible pixel villagers smoothly interpolate along cached street paths between home, workplace, well, tavern, and hall (`dt`-driven in `genesis-app`/`genesis-art`). At `10x–100x`, multiple discrete phases execute per frame within a strict `8 ms` frame budget, skipping visual sub-frame walking altogether so `100x` flies effortlessly at Year 200+ with 1,000+ population!

### 3.6 Precomputed World Topology & Cached Routing (`WorldTopology`, Eliminates QA Bugs 1.1, 2.8, 2.11)
- **Standard Grid:** **`160 × 112` tiles** (`17,920` tiles; crisp at 16px = `2560 × 1792` px — generous room for Twin Continents, Old+New World, 25–35 Archipelago islands, Mountain Spine, Riverlands Delta, while small enough for sub-millisecond topology & rendering!).
- **Computed Once at Worldgen (updated incrementally ONLY on bridge/canal/wall edits):**
  - `landmass_id: Vec<u16>` (`0` = water; `1..=K` = contiguous walkable land + bridged crossings)
  - `water_body_id: Vec<u16>` (`0` = land; `1..=M` = contiguous water)
  - `water_body_size: Vec<u32>` (exact tile count of each water body)
  - `is_ocean: Vec<bool>` (`true` iff `water_body_size >= 80` AND touches map border or major inland sea basin)
  - `is_lake_or_river: Vec<bool>` (`true` iff river tile OR `water_body_size >= 12`)
  - **Puddle Kill Law (Fixes QA Bug 2.8):** `"Fishing camp"` requires adjacent `is_ocean || is_lake_or_river` (NEVER a `< 12`-tile puddle! `puddle_fishing_camps == 0`). `Dock`/`Wooden Pier`/`Stone Harbour` and ocean shipbuilding strictly require `is_ocean` (`landlocked_trade_ports == 0`).
  - **Cached Sea Waypoint Graph (`SeaGraph`):** Coarse `4×4` navigable ocean super-nodes (~400 nodes) + coastal port anchors. A* runs on ~400 nodes in **< 0.05 ms** and caches port-to-port & port-to-beach routes by `(port_a, port_b)` (`ships_blocked_by_islands == 0`, `route_failure_rate < 1%`).
  - **Cached Land Road Graph (`RoadGraph`):** Town-to-town road polylines on the same `landmass_id`; bridges carry `passable_by_foot = !burned` AND `passable_by_ship = true` (ships pass smoothly underneath!).
  - **Precomputed Outside-Wall Beachheads:** Every coastal town caches `outer_landing_tiles: Vec<(u16, u16)>` strictly outside its fortification ring (`amphibious_landed_inside_walls == 0`).
  - **Per-Town Spatial Resident Buckets (`town.residents: Vec<PersonId>`):** All local social, marriage, work, and talking lookups scan `O(25–60)` local residents instead of `O(1,500)` global people!
  - **Pre-Tick Initialization Sync (Fixes QA Bug 2.11):** Worldgen creates starting households, shelters/campfires, roles, and runs `sync_derived_state()` BEFORE Year 1 Spring Day 1 Tick 0 (`uninitialized_year1_zero_pop_towns == 0`).

---

## 4. Complete Feature Matrix (All Sprints 1–25 Parity + Every Deep Simulation System)

### 4.1 Eleven World Geography Presets (`New` World Dialog + Confirmation Modal)
Selectable in `New World` (with seed input, starting camp count option, and mandatory **Confirmation Modal** whenever wiping an active world — fixing QA Bug 1.5; preset ID & name persisted losslessly in Save files — fixing QA Bug 1.4):

1. **`Old World & Uncharted New World`:** All Year-1 settlements spawn strictly on the western Old World continent (`>= 2` regional ancestral cultures); the large eastern New World continent is 100% unsettled at Year 1, forcing Sailing, empty-coast charting, and overseas colonies.
2. **`Twin Continents & Narrow Strait`:** Two balanced continents separated by a central sea and one contestable narrow strait + outer islands.
3. **`Shattered Archipelago`:** 25–38 habitable & rocky islands across open ocean; enables **boosted Archipelago maritime colonial eagerness** & Forward Island Outposts so island-hopping blooms richly by Year 50–150 (fixing QA Suggestion #4).
4. **`Mountain-Spine Pangaea`:** One vast continent bisected N–S by an impassable Mountain Spine with 2–3 defendable Mountain Passes (winter avalanche risk!) + inland steppe basin.
5. **`Great Riverlands & Marsh Delta`:** Broad continental basin carved by navigable braided rivers, fertile floodplains, marsh delta, and highland ore rims — elevating Great Bridges, river tolls, levees, and drained marshes.
6. **`Inland Sea Ring (Mare Nostrum)`:** Ring continent enclosing a navigable central sea ringed by peninsulas, straits, and surrounding highlands.
7. **`Three Crowns`:** Three distinct continental peninsulas/subcontinents radiating around a contested central crossroads island/sea.
8. **`Fractured Fjords & Northern Wastes`:** Deep glacial sea inlets, snowy northern forests, rugged highlands, scarce fertile valleys — favoring Highland Clans, raiders, and timber/iron-for-grain trade.
9. **`Great Steppe & Oasis Basin`:** Broad interior grasslands & arid salt/desert basins linked by fertile river/oasis corridors — favoring cavalry, long-distance caravans, Border Fortresses, and steppe invasions.
10. **`Classic`:** Balanced organic central landmass with bays, rivers, and outer islands.
11. **`Random`:** Deterministically selects one of presets 1–10 from the world seed.

**Universal Worldgen Guarantees:** `>= 23`-tile minimum town spacing, `>= 2` distinct named ancestral cultures at Year 1, zero `"Nameless"` strings, zero blank/void tiles, named geographic Biome Regions (`Lush Floodplain`, `Golden Steppe`, `Ancient Deepwoods`, `Rocky Highlands`, `Frostbound Tundra`, `Misty Marshlands`, `Silver Coast`, etc.) with first-discovery Chronicle alerts, roaming Deer herds, and 6–8 biome-matched Mythic Sites of Power.

### 4.2 Closed-Loop 15-Commodity Economy, Conserved Coin, Land Tenure & Demography
- **15 Biome-Locked & Crafted Commodities (`GoodKind`):**
  - *Food & Fuel:* `Grain` (Plains/Floodplain, Spring–Autumn harvest only!), `Fish` (Coast/River), `Bread` (Mill/Granary/Tavern), `Firewood` (Forest/Tundra — winter hearth need!)
  - *Raw Biome-Locked:* `Timber` (Deepwoods — ships, palisades, bridges, cottages), `Stone` (Highlands — Masonry walls, stone arches, harbours, cathedrals), `IronOre` (Highlands/Mountains — required for Tier 2–3 Army Gear & Tools!), `Salt` (Coast/Marsh/Salt Flats — food preservation), `Wool` (Steppe/Highlands Pastures), `Horses` (Steppe/Oases — required for Cavalry pillar!), `Spice` (Oases/Coast/Exotic Trade), `Herbs` (Deepwoods/Marsh — Apothecary plague remedies)
  - *Crafted Workshops:* `Cloth` (Weaver from Wool), `Tools` (Smithy from IronOre+Timber), `Arms` (Smithy/Obsidian Forge from IronOre), `Brew` (Tavern from Grain+Spice), `Luxuries` (Market/Kiln/Weaver)
- **Closed-Loop Conserved Coin (`EconomyLedger`):**
  - Every transfer (`transfer_coin(from, to, amount)`) moves integer gold between Households, Town Treasuries, Guild Chests, Mercenary/Adventurer Camps, and Foreign Creditors. Coin enters ONLY via explicit minting (`Coinage` tech / highland silver mines / ruin salvage) and leaves ONLY via rare shipwrecks/sacks.
  - Real loop: Villager production → Local Market & Physical Land Caravans / Sea Trade Cogs → Household Wealth + Noble Estate Rents + Town Taxes + Bridge/Pass Tolls → Town/Realm Treasury → Scaffold construction, Garrison wages (`2g/season`), Field Army upkeep (`3g/season`), Mercenary contracts, and Councillor salaries.
- **Sovereign Debt & Creditor Leverage:**
  - Realms hitting `0g` borrow from wealthy Magnates, Merchant Guilds, or Maritime Merchant Republics (`50–300g` at interest).
  - Unpaid garrisons lose morale; unpaid Mercenaries **mutiny** (raiding or seizing a frontier town as a Mercenary Principality!); defaulting gives creditors **Strong Hooks**, **Tax/Toll Seizure**, or a **Debt War** casus belli!
- **Meaningful Land Tenure (`estate_share_bp: 0..=10000`):**
  - Tracks `% noble estates` vs `% freehold` directly from actual `Property` owners in each town.
  - During famines/bad harvests, rich Noble Houses buy out indebted freeholders. Above `70–85%` noble estates, heavy noble levies & aristocratic income rise while peasant poverty climbs — organically igniting **Peasant Revolts**, **Bread Riots**, and **Charter Demands**!
- **Local Carrying-Capacity Demography (Zero Magic Global Birth Faucet):**
  - Each town's `carrying_capacity` derives from local Farms + Pastures + Fisheries + Granary food buffer + Residential Housing slots.
  - Birth rate tapers naturally from local `pop / carrying_capacity` and household food security (never elder deaths!). Overcrowded thriving towns (`> 80%` capacity) organically dispatch **Overcrowded Colonies** onto empty frontiers or overseas islands. Bloody wars create real **generational labor shortages** and post-war War Exhaustion.
- **6-Tier Dynamic Economy With Hard Crisis Caps (Fixes QA Bug 2.3):**
  - Bands: `Ruined (0–19)`, `Crisis (20–34)`, `Struggling (35–49)`, `Steady (50–69)`, `Prosperous (70–84)`, `Booming (85–100)`.
  - **Hard State Ceilings:**
    - Active `[SIEGE]`, `(REVOLT)`, `[RIOT]`, or Active Famine/Plague → **Hard-capped `<= 34` (`Crisis` / `Ruined`)** — NEVER `Steady`, `Prosperous`, or `Booming`!
    - Active `[WAR]`, `Blockaded Port`, `Guild Strike`, or `Sovereign Debt > 50% annual income` → **Hard-capped `<= 69` (`Steady`)** — NEVER `Prosperous` or `Booming`!
  - **Honest Cause Text:** `EconomyBreakdown` stores the exact signed drivers (`Trade +18`, `Siege -45`, `Debt -25`, `High Taxes -15`, etc.); Overview/Places reads the largest positive/negative drivers directly (impossible to blame `"harsh taxes"` when taxes are `Low` — `econ_cause_contradiction == 0`!).
- **Buildings (3-Tier Multiplicity), Visible Scaffolds, Great Works, Roads, Bridges, Ecology & Historical Ruins:**
  - **3-Tier Multiplicity:**
    - *Tier 1 (Max 1 per town, upgradable in place):* `Town Hall` (Moot Hall → Burgess Keep → Stone Keep → Citadel), `Temple` (Wayside Shrine → Chapel → Abbey → Grand Cathedral), `Granary`, `Dock` (`Wooden Pier → Stone Harbour → Grand Port`), `Market` (strictly requires `Mathematics`!), `Smithy`, `Windmill`, `Tavern`, `Library`, `Apothecary`, `Guardhouse`, `Weaver`, `Kiln`, `Well`, `Graveyard`.
    - *Tier 2 (Bounded multiples):* `Farm Plot`, `Pasture`, `Bridge` (Timber → Stone Arch), `Watchtower`, `Gatehouse` / `Water-Gate`.
    - *Tier 3 (Unlimited multiples):* `Dwelling` (Household-driven `Mud Hut → Timber Cottage → Stone Townhouse → Noble Estate`).
  - **Visible Scaffolds:** Every new building, upgrade, wall segment, bridge, or Great Work starts as a physical `Scaffold` (`0..100%`) requiring real `Timber`/`Stone` hauled by builders.
  - **6 Multi-Year Communal Great Works:** `Drain Marsh`, `Clear Ancient Ruins`, `Deep Stone Cistern`, `Grand Monument`, `Great Cathedral`, `Great Toll Bridge`.
  - **Organic Road Evolution & Toll Bridges:** Heavy caravan traffic wears Dirt Roads → Cobblestone → Paved Highways (`Engineering`). Timber Bridges (`1–4` tiles, ship-passable underneath!) collect caravan tolls, grant bridge-chokepoint defense, and can be **burned** during invasions to stall armies; Stone Arch Bridges cannot burn.
  - **Ecological Pressure & Urban Decay → Historical Ruins:** Heavy logging/over-farming without `Crop Rotation`/`Canals`/`Levees` slowly thins nearby woods or tires soil. Towns whose population falls to `0` (repeated sacks, long blockade, plague) decay into persistent **`HistoricalRuin`** sites preserving their name, founding/fall years, surviving stonework, buried heirlooms, and unspread tech fragments — becoming organic future **Delve** or **Resettlement** sites!

### 4.3 Full CK3 Feudalism, Internal Politics, Laws, Non-State Actors & Delayed Information
- **Multi-Tier *De Jure* Feudalism:**
  - Barony/County (`1` per Town) → **De Jure Duchy** (`2–3` neighboring towns under a Duke/Duchess) → **De Jure Vassal Kingdom** (`2+` Duchies / `4–6` towns under a Vassal King/Queen inside an Empire) → **De Jure Empire** (cemented organically after `5+` towns + `>= 1` De Jure Duchy/Kingdom held `20` uninterrupted years with solvency & `>= 60%` legitimacy).
  - **35-Year De Jure Drift:** Non-De Jure towns/duchies held continuously for `35` years drift De Jure (`De Jure drift into Kingdom of X: 22/35 yrs`); losing De Jure land grants persistent **Reunification Claims** (`-18` Independence Desire for De Jure liege; `+10` desire & `-15%` tax for non-De Jure).
  - **Tenure Loyalty (Resets on Succession):** Starts at `+10` Independence Desire for an untried monarch, decreasing `-2/yr` down to `-30` loyal tenure bonus; resets to `+10` on every ruler death/deposition!
  - **Domain Limit & Feudal Contracts:** Chief `2`, Duke `3`, King `3`, Emperor `4` (`+1` for high Stewardship/Leadership). Conquered/revoked/fort towns enter monarch's domain first, driving organic AI `Grant Title`. Structured `FeudalContract` (`Tax: Low/Normal/High`, `Levy: Low/Normal/High` scaling actual mustered levies `0.40x / 0.65x / 0.90x`, plus up to 2 Special Rights: `Guaranteed Council Seat`, `Religious Protection`, `Coinage & Trade Rights`, `Title Revocation Protection`). Counts under a Duke route tax & levy shares through their Duke!
- **4 Unified Faction Types (Strict 1 Active Faction Per Vassal — `multi_faction_members == 0`):**
  1. **Unified Independence Faction:** All separatist vassals in a realm join ONE unified faction war (killing 10-way solo cascades).
  2. **Claimant Faction:** Rallies behind a sibling, cousin, or deposed claimant to seize the Crown while keeping the Empire intact.
  3. **Liberty / Charter Faction:** Pushes to lower Crown Authority/taxes or win a Free Chartered City charter.
  4. **Regency Coup Faction:** Fires during child regencies (`age < 16`) as ambitious Regents entrench, embezzle, or attempt usurpation.
  - Plus **Vassal-on-Vassal Border Wars** allowed under `Low` Crown Authority (prohibited under `High` Crown Authority).
- **5-Seat Working Councils & Actionable Laws:** `Marshal`, `Steward`, `Spymaster`, `Court Chaplain`, `Chancellor`. Top `2–3` strongest vassals flagged **Powerful Vassals** (`-30 Wants seat on council` if snubbed). Actionable Succession Laws (`Primogeniture`, `Partition`, `Feudal Elective`, `Tanistry`), Taxation, Levies, Crown Authority, Religious Policy.
- **Dynastic Personal Unions:** Marriage/inheritance uniting two crowns executes a clean **Personal Union** (single primary capital, higher tier promoted, secondary crown kept as Domain up to limit or cleanly established as a Vassal Kingdom/Duchy, logged as `United Crowns`, `dual_capital_rulers == 0`).
- **4 Peaceful Expansion Paths:** Voluntary Fealty (with `0` revolts within 5 years!), Dynastic Marriage/Personal Union, Trade Charter/Federation, Protective Vassalization.
- **Non-State Actors:**
  - **Merchant & Craft Guilds:** Cross-town chapters, Guildmaster, treasury, workshop sponsorship, apprentice funding, and **Guild Strikes** if harshly taxed or chartered rights breached.
  - **Monastic & Holy Orders:** Fortified Abbeys/Commanderies educating noble wards, curbing plague mortality, and deploying disciplined troops in Holy Wars.
  - **Mobile Landless Camps (`Mercenary`, `Adventurer`, `Outlaw`):** Real named characters (`3–12` souls), visible map tents/banners, taking contracts (`Military Hire`, `Caravan Escort`, `Bandit Hunt`, `Frontier Conquest Adventure` — strictly fighting real defenders/militia, `bloodless_conquest_adventures == 0`!). Fully **inhabitable**!
- **Delayed Carrier-Driven Information & Universal `can_towns_interact()` Fog Gate:**
  - Single authoritative helper `can_towns_interact(town_a, town_b, require_route, allow_sea)` gating **ALL** diplomacy, coalitions, neighbor wariness, raids, migrations, marriages, schemes, and faith spread (`unknown_neighbour_leaks == 0`, `unknown_migrations == 0`, `unknown_raids == 0`, `unknown_faith_spreads == 0`, `unknown_dip_or_war_links == 0`).
  - **Known World Display Formula (Fixes QA Bug 2.2):** `known_count = town.known_towns.iter().filter(|&&id| id != town.id && is_living(id)).count()`, `total_other = living_town_count.saturating_sub(1)` → `"knows of {known_count} of {total_other} other towns"` (`wrong_known_world_denominator == 0`).
  - **Carrier Latency & Rumor Chains:** Each town's `IntelRecord { last_seen_year, known_ruler, known_war_state, known_plague }` updates ONLY when a physical caravan, ship, envoy, army, or refugee arrives! Distant colonies react to an Emperor's death or capital fall only when the next ship docks. Trade hubs pass second-hand **Rumors** of `C` from `B` to `A`, giving Sea Explorers directional leads without unlocking omniscient diplomacy!

### 4.4 Warfare, 3-Pillar Armies, 4 Gear Tiers, 2-Phase Battles, Hard Sieges & Persistent Fleets
- **Pooled Multi-Town Levies:** Kingdoms/Duchies/Empires muster Crown Domain (`100%`) + loyal vassal contracted levies (`40%/65%/90%`) + Standing Retinue + Mercenaries/Holy Orders into cohesive hosts (`"Empire of Aehalholm army 24 (from 5 towns)"`), plus immediate **Mutual Defense** of attacked vassal towns.
- **3-Pillar Army Composition:**
  - `Infantry / Pikemen` (Feudal / Chartered Cities — excels holding walls, bridges, hills)
  - `Cavalry / Retinue Knights` (Steppe / Rich Estates with `Horses` — dominates open plains & Phase 2 Pursuit!)
  - `Archers / Skirmishers / Marines` (Highlands / Forests / Maritime Republics — excels in passes, forests, ramparts, naval volleys & beachheads)
- **4 Army Gear Tiers (Unified `0..=3` Everywhere — Fixes QA Bug 2.10!):**
  - `Tier 0` — *Levy Rabble* (`1.00x`)
  - `Tier 1` — *Spears & Leather* (`1.25x`, requires `Palisades` or `Pottery` + treasury `>= 60g`)
  - `Tier 2` — *Iron Mail & Blades* (`1.55x`, requires `Metallurgy` + `Smithy` + `IronOre/Arms` supply + treasury `>= 180g`)
  - `Tier 3` — *Steel Plate & Masterwork Arms* (`1.95x`, requires `Steel Arms` + `Smithy` + `IronOre/Arms` + treasury `>= 380g`, or `Obsidian Forge`/`Fallen Star` access)
  - Bankrupt or iron-starved towns degrade a gear tier organically! Single formatter `GearTier::label()` used in Town Overview AND Battle Logs.
- **2-Phase Battle Engine (`Clash → Rout & Pursuit`) + Ransom Economy:**
  - **Phase 1 (Clash):** Sums every soldier's personal `Combat (0..100) × home_town.gear_tier.mult()` + Standing Retinue (`+25%`) + Knights/Mythic Weapons + Commander `Leadership`/Traits/Bloodline/Artifacts + Terrain/Bridge/Wall/Composition Triangle + deterministic tactical roll (`±15%`). Stores exact transparent `LastBattleReport` for Town Overview & Chronicle.
  - **Phase 2 (Rout & Pursuit):** Broken side retreats; winning Cavalry & Archers inflict pursuit casualties (applied via atomic `on_person_died` FIRST!) and then take prisoners **strictly from surviving (`alive == true`) retreating soldiers/nobles** (`slain_and_captured_same_person == 0`).
  - **Ransom Economy:** Captors negotiate closed-loop gold ransoms (`50–300g` by rank) or hold key nobles/rulers for war score (`+15..50%`).
  - **Seasonal Campaigning:** Marching in Winter or across Mountain Passes/Tundra inflicts cold/supply attrition unless led by reckless/zealous commanders.
- **Hard Siege Lockdowns & Naval Blockades:**
  - All land gates lock immediately (`siege_breaches_by_civilians == 0`).
  - Besieged towns burn `Granary` stores daily (`Siege stores: N days left`, tuned to `18–45` days normal, `50–75` days with upgraded Granary + Deep Cistern + skilled Steward) while besiegers camp & forage up to `60–90` days → real **Starvation**, **Siege Plague**, **Bread Riots**, and **Gate Surrenders**.
  - **Open-Harbour Sea Supply Exception:** Unblockaded ocean ports receive sea food runs slowing starvation dramatically.
  - **Outside-Walls Amphibious Landings & Automatic Naval Blockades:** Invading fleets use `SeaGraph` A* around islands, disembark strictly onto `outer_landing_tiles` outside enemy walls (`amphibious_landed_inside_walls == 0`), and automatically station War Galleys offshore to enforce a visible **Naval Blockade** (rendered as crisp **iron harbour chain + crossed red anchor pennant** on the water beside the pier; `amphibious_siege_without_blockade == 0`).
  - **Siege Engines:** Unlocked strictly by `Siegecraft` (`Trebuchets` & `Siege Rams` rendered on the siege line breaching Stone Walls).
- **Persistent Ship Stock, Naval Battles, Corsairs & Colonial Maturation:**
  - Physical vessels (`ShipId`) built from `Timber` + `Coin` at `Dock`/`Harbour`/`Grand Port`: `FishingBoat`, `TradeCog`, `ExplorerCaravel`, `WarGalley`, `TroopTransport`, `CorsairRaider`. Losing a decisive Naval Battle strips amphibious projection until ships are rebuilt!
  - **Commerce Raiding:** Warring Warships & emergent Pirate Corsairs raid enemy merchant cogs on rich sea lanes.
  - **Sector-Tracking Sea Explorers & Overseas Colonies:** Explorers chart unexplored ocean sectors and uninhabited coasts (`>= 23` tiles from towns) into `charted_colony_sites`. Once a realm holds `>= 2` charted sites (or `>= 80%` ocean charted), it prioritizes **Colonial Ships** (never dumping settlers into an existing city while empty islands exist — `colony_dumped_while_empty_islands_exist == 0`!).
  - Every overseas colony inherits **all Era I techs + ~55% of Era II techs (mandatory `Sailing` + `Agriculture`)**, starts at `dev = max(15, parent_dev * 30%)`, immediately spawns a built **Wooden Pier** (`overseas_colony_zero_tech == 0`, `overseas_colony_without_port == 0`), and matures through **`Outpost` (6–10 pop forward staging harbor) → `Supported Colony` → `Self-Sufficient Dominion`** (accumulating Colonial Autonomy Desire over 60–100 years → Wars of Colonial Independence!).
- **Self-Sufficient Field Travelers:** ALL `inField` actors (`Explorers`, `Settlers`, `Armies`, `Adventurers`, `Caravans`, `Envoys`, `Delvers`, `Pilgrims`) depart with `12–25` days of packed rations/water (`Exploration` cuts burn up to `40%`, speeds travel `+15%..+45%`), pitch visible night **Field Camps**, **forage/hunt** wild tiles (`Foraging/Gathering` skill scales yield), and rest/restock at neutral/friendly foreign towns (`in_field_walk_home_aborts == 0`).

### 4.5 Cultures, 4 Town Power Blocs, 27 Technologies, Evolving Faiths & Mysticism
- **4 Internal Town Power Blocs (`Nobility`, `Burghers`, `Clergy`, `Folk`, summing to `100%`):**
  - Evolve annually from actual infrastructure & society (Estates/Walls/Wars → Nobility; Harbours/Markets/Caravans/Guilds → Burghers; Temples/Holy Sites/Relics/Miracles → Clergy; Frontier/Pastures/Highlands/Freeholds → Folk).
  - Organically drive the **5 Ways of Life** (strictly gated until Era II or `pop >= 18` + institutions; zero Year-5 `Sacred City` flood, `early_archetypes_before_y20 == 0`, `sacred_city_share <= 45%`), and allow **mid-game constitutional transformations** (e.g., booming coastal feudal town's Burghers forcing a Maritime Merchant Republic charter!).
- **Slow, Distance-Driven Culture Evolution:**
  - `>= 2` distinct named ancestral cultures at Year 1 on every map preset (`starting_ancestral_cultures >= 2`, `nameless_cultures == 0`).
  - **Divergence** requires ALL THREE: (1) different continent/island OR `>= 55` tiles overland / across Mountain Spine, (2) political independence/foreign rule, AND (3) `65` uninterrupted years (`close_or_young_divergences == 0`).
  - **Hybridization** requires `45` uninterrupted years of cross-cultural rule + `>= 50%` Cultural Acceptance, always picking **2 distinct non-repeating traditions** (`duplicate_hybrid_traditions == 0`).
- **27 Technologies Across 4 Historical Eras (Strict Tech-Gating + Experiential Discovery + Dark Age Regression):**
  - **Era I — Frontier & Timber (7):** `Agriculture`, `Animal Husbandry`, `Pottery`, `Carpentry`, `Herbalism`, `Sailing`, `Palisades` *(unlocks burnable Timber Palisades; Year-1 starts unfortified!)*
  - **Era II — Feudal Consolidation (7):** `Legal Codes`, `Metallurgy` *(unlocks Smithy & Gear Tier 2)*, `Masonry` *(strictly required for Stone Walls & Stone Arch Bridges — `stone_walls_without_masonry == 0`!)*, `Writing`, `Crop Rotation`, `Shipbuilding`, `Milling`
  - **Era III — High Medieval & Guilds (7):** `Guild Charters`, `Coinage`, `Cartography`, `Mathematics` *(strictly required for `Market` — fixes QA Bug 2.10!)*, `Siegecraft` *(strictly required for Trebuchets/Rams!)*, `Feudal Heraldry`, `Quarantine`
  - **Era IV — Late Imperial & Upheaval (6):** `Steel Arms` *(unlocks Gear Tier 3)*, `Engineering` *(unlocks Paved Roads, Canals, Levees, Great Bridges)*, `Ocean Navigation`, `Grand Architecture` *(Cathedrals/Citadels)*, `Banking & Credit`, `Printing & Lore`
  - **Single-Source-of-Truth `EraRequirementCheck` (Fixes QA Bug 2.1):** One pure function evaluates clauses and outputs `(met, total, missing_clauses)`. Whenever `missing_clauses` is non-empty, `met < total` is guaranteed (`contradictory_era_requirement_text == 0`).
  - **Experiential Discovery + Diffusion + Dark Ages:** Active fishing/sailing boosts maritime techs; sieges boost fortification/siegecraft; trade boosts coinage/math; techs diffuse along physical trade routes & migrating scholars; repeated sacks destroying a town's `Library` & scholars can cause **localized tech regression (Dark Ages)**, rediscoverable later via delving or trade!
- **Evolving Institutional Faiths:**
  - Year 1 begins with `No Faith` (or organic early folk shrines) — Prophets organically found named Faiths picking **3 Doctrines** (`Warrior Clergy`, `Sacred Hospitality`, `Monastic Scholars`, `Tithe Wealth`, `Divine Kingship`, `Tolerant Syncretism`, `Ascetic Vows`).
  - Organized faiths seat a **Head of Faith** (Coronations, Excommunications, Invasion Claims, Multi-Realm Crusades). Wealthy/corrupt dominant faiths spark organic **Puritan Reformation Heresies**, while peaceful multi-faith trade hubs (`50+` yrs) birth **Syncretic Faiths** (maintaining `>= 3` living faiths organically).
  - **Strict Faith Invariants:** Zero self-faith heresy arrests (`imprisoned_own_faith_leader == 0`), zero living-person `"Ashes/Bones"` relics (`living_ashes_relic == 0`), zero `"won 0 converts"` Chronicle spam!
- **All 12 Mechanically Active Mythic Sites of Power (6–8 Biome-Matched Per Map, `decorative_only_mythic_sites == 0`):**
  1. **The Fallen Star** *(Meteor Crater / Steppe)*: Yields Star-Metal (unlocks Mythic weapon forging, `+20%` scholarship) & draws apocalyptic cults/conquest claims.
  2. **The Hollow Oak / Whispering World-Tree** *(Ancient Deepwoods)*: Strong plague resistance firewall, `+20%` crop yield, elder health mending; prized Holy War target.
  3. **The Sunless Barrow** *(Dread Hills / Wastes)*: `+15%` enemy battle morale shock & `+15%` scheme power; `+3 Stress/yr` & `-15` pious clergy opinion.
  4. **The Oracle's Spring** *(Highland / Oasis Spire)*: Periodically issues World Omens & Prophecies, `+Diplomacy/Scholarship`, attracts wealthy cross-border pilgrims.
  5. **The Sunken Vault** *(Coastal / Island Ruin)*: Salvages `3` cut stone/season; high-risk coastal delve rich in Mythic Artifacts (requires Sailing/coast).
  6. **The Leviathan's Graveyard** *(Open Sea / Storm Reef)*: Controlling ocean port gains `+20%` warship strength, `+25%` sea-explorer sighting range, sea-ivory trade, storm hazards.
  7. **The Obsidian Forge** *(Volcanic / Mountain Spine)*: `+15%` garrison & levy fighting strength, seasonal arms output, unlocks Obsidian/Mythic weapon forging.
  8. **The Mirror Lake** *(Inland Water / Riverlands)*: `+25%` Spymaster secret discovery & scheme secrecy; `+2 Stress/yr` paranoia on schemers.
  9. **The Glass Spire** *(Desert / Steppe Oasis)*: `+25%` scholar tech research speed & buffers town against Drought/Little Ice Age famine.
  10. **The Weeping Monolith** *(Marsh / Mire)*: Potent alchemical plague remedies + `+20%` poison-plot lethality; reckless delves risk sickness/curses.
  11. **The Eternal Beacon** *(Strait / Peninsula Coast)*: `+25%` maritime trade income & shields friendly ships from corsairs/storms; pulls sea lanes through its strait.
  12. **The Crown of Stones** *(Highlands / Fjords / Tundra)*: `+15%` ruler legitimacy, `-8` vassal independence desire, `+15%` honor-duel/clan combat prowess.
- **All 16 Unique Consequential Mythic Artifacts (`duplicate_mythic_artifacts == 0`, Powers + Real Trade-Offs + Covet/Theft/Loot):**
  - *Arms & War:* (1) **Starforged Blade** (`+25` Combat/Duels, `+15%` shock / draws duelists & theft), (2) **Blade of Murmurs** (`+20` Combat, `+20%` murder/scheme / `+4 Stress/yr`, Wrathful/Reclusive risk), (3) **Horn of the Old Kings** (`+20%` levy morale & rallying / `-10` wary neighbour opinion), (4) **Aegis of the First Wall** (`+25%` siege defense & survival / `+2` upkeep strain on Content/Cautious holders).
  - *Crowns & Rule:* (5) **Crown of the Sunless King** (`+25%` scheme, `-10` vassal faction desire, `+15` legitimacy / `+5 Stress/yr`, `-20` clergy opinion), (6) **Diadem of Concord** (`+15` vassal/diplomacy opinion, `+20%` cultural acceptance / `+15` Stress on offensive war or execution), (7) **Sceptre of the Golden Scale** (`+20%` town tax/trade, Senate/Guild vote sway / attracts raiders, embezzlers & greedy wars).
  - *Arcane, Lore & Intrigue:* (8) **Chalice of the Oracle** (`+20` Scholarship/Diplomacy, accelerates Tech & Prophecies / fiercely coveted by scholars & Heads of Faith), (9) **Tome of Unmaking** (`+30%` hostile scheme, major Tech insights / `+6 Stress/yr`, madness risk, Excommunication cause if exposed), (10) **Veil of the Mirror** (`+30%` Spymaster discovery, `+25%` secrecy / `-10` warm diplomacy opinion), (11) **Loom of Oaths** (upgrades Weak→Strong Hooks, boosts alliance/betrothal acceptance / oathbreaking inflicts `Oath-Cursed` Bloodline Curse!).
  - *Nature, Sea & Faith:* (12) **Bough of the World-Tree** (`+20%` fertility & plague resistance / drives jealous Holy Wars), (13) **Compass of the Drowned Star** (`+35%` ship/explorer speed, naval combat odds, coast charting / heavy corsair targeting), (14) **Lantern of the Dawn** (`+20%` Faith fervor/conversion, curbs Plague & Siege Sickness, wards curses / `-20` rival faith hostility), (15) **Heart of the Hearth-Stone** (shields Winter/Little Ice Age firewood & famine shocks, `+20%` Great Work speed / lowers offensive war appetite), (16) **Vial of the Mire** (cuts plague mortality, `+20%` poison lethality / `-15` zealous scandal if caught plotting).
  - Duplicate ordinary heirloom names use clean Roman numerals (`II`, `III`, `IV`) — NEVER stacked `"the Younger the Younger"`.
- **Ruin/Site Delving, Omens, `Child of Prophecy` & Hereditary Bloodlines:**
  - Physical `inField` expedition to Mythic Sites or Historical Ruins (direct for Adventurers/Knights/Scholars, or **Patron-Sponsored** by Rulers/Nobles!) triggering 3-choice trait/Stress-tagged Delve Dilemma Cards.
  - Rare **World Omens** (`Great Comet`, `Blood Moon`, `Eclipse of Crowns`, `Oracle's Pronouncement`) designate an age-gated **`Child of Prophecy`** (`age <= 20`, visible badge, charismatic pull, fearful monarch plots, fully inhabitable!).
  - **Hereditary Bloodlines:** Blessings (`Star-Touched`, `Grove-Blessed`, `Miracle-Born`, `Beacon-Sworn`) & Curses (`Barrow-Blighted`, `Shadow-Marked`, `Oath-Cursed`, liftable via Penitent Pilgrimage, Great Cathedral, or Answered Prayer), displayed on Character Sheet & Dynasty Tree Header.

### 4.6 The 4 "Living Soul" Layers & Generational Continuity
1. **16-Axis Personality `Mind` Driving Macro History:**
   - 8 bipolar axes (`-100..=100` = 16 poles: `Brave/Cautious`, `Compassionate/Cruel`, `Zealous/Cynical`, `Generous/Greedy`, `Just/Arbitrary`, `Ambitious/Content`, `Honest/Deceitful`, `Gregarious/Shy`) + 3 visible Trait Pills + Coping Traits (`Drunkard`, `Reclusive`, `Flagellant`, `Confidant`).
   - Directly wired into AI macro policy: war appetite, peace generosity, debt/lending strategy, tax/granary policy, heresy tolerance, prisoner execution vs ransom, and Stress accumulation (`Cruel/Greedy` vs `Compassionate/Generous` and `Brave/Ambitious` vs `Cautious/Content` produce measurable historical divergence!).
2. **Generational Continuity (`Wards/Hostages`, `House Memory`, `Refugee Brain Drain`, `Carrier Plagues`, `Climate & Hazards`):**
   - Children `8–15` can be **Wards**, **Apprentices**, or peace-treaty **Diplomatic Hostages** — guardians shape their traits, skills, faith, and culture (peaceful generational assimilation!).
   - **House-Level Memory & Blood Feuds:** Major deeds/atrocities persist on the `House` for 3–4 generations (deduplicated!).
   - **Skilled Refugee Brain Drain:** Sacked/plagued/persecuted towns send fleeing Master Smiths, Scholars, and Architects to tolerant neighbors, carrying real tech & craft skill.
   - **Carrier-Driven Plagues:** Emerge from siege squalor/overcrowding/God Power, travel strictly via physical caravans/ships/armies/refugees, grant acquired immunity to survivors, and force Rulers into real **Close Gates & Ports vs Keep Trade Open** choices.
   - **Multi-Year Climate Cycles & Biome Hazards:** Slow 5–10 year oscillations (`Mild`, `Bountiful Era`, `Great Drought`, `Little Ice Age`) + **season-locked weather strings** (Spring rain / Summer storm / Autumn gale / Winter snow — NEVER `"Spring rain"` in Winter!) + biome hazards (River Floods mitigated by `Levees`, Coastal Storms mitigated by `Eternal Beacon`/`Cartography`, Mountain Pass Avalanches in Winter, Winter Predator Packs).
3. **Peacetime Living Culture:** Prosperous towns organically host **Grand Market Fairs**, **Knightly Tournaments**, and **Holy Pilgrimages**, while **Wandering Bards, Scholars & Master Artisans** spread tales, house prestige, and craft knowledge between towns.
4. **Self-Organizing Named History, 7 Milestones & Epitaphs:**
   - **Causal Chronicle (`Why / Sparked by / Led to`):** Clickable entries linking to towns/people/wars.
   - **Named History:** Auto-named Wars (`Cause → Decisive Battle → Outcome`), Named Historical Ages (`Age of First Hearths`, `Age of Iron & Crowns`, `Age of the Great Frost`, etc.), and auto-generated 2-line **Character Epitaphs** upon notable deaths.
   - **7 World Milestones (`[bool; 7]`, strictly `0/7..=7/7`, monotonic, persisted in Save — fixes QA Bugs 1.4 & 2.10!):** (0) First Stone Walls, (1) First Kingdom Crowned, (2) First Overseas Colony Founded, (3) First Mythic Artifact Unearthed, (4) First Era III Metropolis, (5) First Grand Cathedral/Monument, (6) First Empire / Era IV Dawn.

### 4.7 God Mode (12 Powers + Interactive Prayers) & Inhabit Mode (Full Agency)
- **God Mode:**
  - **12 Bottom-Bar Divine Powers:** `Bless`, `Heal`, `Afflict`, `Genius`, `Rain`, `Drought`, `Plague`, `Deer`, `Wisdom`, `Migrate`, `Discord`, `Concord`.
  - **Interactive Prayers & Divine Favour:** Mortals petition for rain, heirs, healing, victory, wisdom, or signs against tyrants; answering costs/shapes **Divine Favour** & mortal theology (`Merciful / Wrathful / Arcane`), inspiring prophets, miracles, or bloodlines.
- **Inhabit Mode (Zero "Through-Glass" Gap):**
  - **Locked Player Occupation + Daily Routine Orders (`Work`, `Train`, `Market`, `Tavern`, `Hearth`, `Rest`)** so AI never randomly changes your commoner's job.
  - **Contextual Bottom Role Action Bar (Tooltips strictly ABOVE bar!):**
    - *Ruler Bar* (ALL sitting rulers including **Archons, Mayors, High Priests, Dukes, Kings, Emperors**!): `War & Peace` (strictly hides `Offer Peace` while at peace; names exact enemy when at war; target picker + Cancel!), `Taxes & Laws`, `Vassal Charter` (target picker + Cancel!), `Send Envoy` (target picker + Cancel!), `Feast / Granary / Great Work`, `Council & Research`, `War Directive` (`Besiege / Relieve / Blockade / Defend / Lead Host`).
    - *Noble / Councillor Bar:* `Join / Lead Faction`, `Sway or Bribe` (target picker + Cancel!), `Challenge Rival`, `Plot Against Rival`, `Sponsor Delve / Patronize`.
    - *Clergy Bar:* `Preach & Convert`, `Reform / Heresy`, `Mediate Feud`, `Call Pilgrimage`, `Tend Plague / Excommunicate`.
    - *Commoner / Burgher Bar:* `Work & Master Craft`, `Buy/Upgrade Property` (Cottage → Workshop → Ship → Estate!), `Guild / Trade Voyage`, `Swear Vengeance` (target picker + Cancel; **blocked** if target already sworn!), `Delve Site / Lead Settlers`.
    - *Landless Camp Bar:* `Move Camp` (captain + band physically walk together!), `Seek Contract`, `Recruit Followers`, `Launch Conquest Adventure` (real fought battle!), `Delve Site`, `Petition Lord for Land`.
    - *Child (`age < 16`) Bar:* All 5 adult actions cleanly locked with `"Too young (under 16)"`; child can Study / Train with Mentor (`child_illegal_actions == 0`).
  - **Targeted Click-Any-NPC Interaction Menu (`39` actions):** Clicking any NPC while inhabiting opens `Actions on [Name]` with live **Opinion Breakdown** tooltip (positioned cleanly left of drawer), **Acceptance % math**, **`[Use Hook]` toggle**, and **Trait-Matched Stress Preview** (`[+25 Stress: Compassionate]`, never mismatched!).
  - **4 Playable 5-Step Non-Ruler Life Paths:** `Craft & Merchant`, `Sword & Adventurer`, `Shadow`, `Faith` — **canonical `5` steps everywhere** (`step X of 5` in BOTH Dilemma Card AND Character Sheet — fixes QA Bug 2.10!).
  - **Dilemma Cards & Mental Break Cards:** Auto-hide overlapping map legends; non-breaking `[±X Stress: Trait]` tags.
  - **Succession Handoff Modal:** On inhabited character's death, presents Epitaph + stats + one-click `Continue as Heir [Name]`, pick Dynasty Member, or `Ascend to God Mode`.
  - **Watchlist (`★ Pin`) & Customizable `Auto-Slow`:** Pin characters, bloodlines, or Mythic Artifacts to a compact HUD chip; configure Auto-Slow filters (`My House`, `My Realm`, `Mythic/Omens`, `All World`) and persist Auto-Slow state in Save files!

---

## 5. Exact UI, Visual & Typography Specification (`crates/genesis-art` + `crates/genesis-app`)

### 5.1 Pixel-Art Visual Parity With All 12 Reference Screenshots (`crates/genesis-art`)
- **16×16 Procedural Tile & Sprite Atlas (Zero External Assets, Deterministic Hashing):**
  - *4 Seasonal Palettes (`Spring`, `Summer`, `Autumn`, `Winter`):* Deep ocean with subtle animated wave dashes, cyan-blue coastal shallow ring, rivers/lakes with horizontal ripples, emerald wildflower grass, layered pine/oak Deepwoods canopies, ochre beaches/steppes/deserts, olive-teal marshes, snow-capped craggy mountains, tilled/green/golden farm rows, fenced pastures with tiny sheep/cattle, dirt roads upgrading to cobblestone/paved plazas, timber & stone arch bridges.
  - *Fortifications:* Burnable wooden **Timber Palisades** → beveled light-grey **Stone Walls** (4-bit cardinal bitmask auto-tiling), round corner **Watchtowers** flying realm flags, iron-gated **Gatehouses**, and river **Water-Gates** (matching `Dramoor` screenshots!).
  - *Buildings & Monuments:* 16×16 distinct icons with warm yellow lit windows at Dusk/Night (Cottages Tier 1–4, Town Hall/Keep/Citadel, rotating-sail Windmill, glowing Smithy anvil, orange Kiln oven, striped Market awning, blue-roof Library, red-cross Apothecary, purple/gold Temple & multi-tile golden-domed Grand Cathedral, Tavern, Granary, Guardhouse, Weaver, Wooden Pier / Stone Harbour / Grand Port, Graveyard, plus **visible construction Scaffolds** with hammer icon & green progress bar!).
  - *Entities & Role Silhouettes:* 16×16 villagers with atomic single-pass body+clothes+hair+accessory rendering (physically impossible to produce ghost floating hair/clothes! `orphaned_or_bodyless_sprites == 0`): gold crown & royal cloak for Rulers, helm + spear + shield for Soldiers/Knights, hooded robe + staff for Clergy, apron/hammer for Smiths/Builders, travel hat/pack for Merchants/Envoys; subtle pixel activity icons at Intimate Zoom.
  - *Vessels, Sieges & Mythic Sites:* Fishing Boats, Trade Cogs (white/tan sails), Explorer Caravels, War Galleys (red pennants), Pirate Corsairs (black flags), Harbor Blockade **iron chain + crossed red anchor pennant** (no placeholder white box!), Siege Trebuchets/Rams/tents/smoke plumes, Field Campfires, Deer herds, and **12 unique glowing Mythic Site landmarks** (e.g., volcanic orange-glowing Obsidian Forge, aquatic blue-aura Sunken Vault pillars, radiant Eternal Beacon, ancient Hollow Oak) + **32×32 procedural Character Portraits**!
- **Dynamic Lighting & Clean Weather Pass:**
  - Time-of-day ambient tint (`Dawn` warm rose, `Day` neutral, `Dusk` amber, `Night` deep indigo) + additive circular warm orange torchlight halos around cottages, smithies, braziers, campfires, gates, and volcanic sites.
  - Clean full-viewport screen-space diagonal rain streaks (Spring–Autumn storms) and crisp snow flurries (Winter) — **strictly clipped to the map viewport with zero horizontal ocean strip artifact** (fixes QA Bug 3.2!).
- **3-Tier Semantic Zoom:**
  - *Intimate Street Zoom (`2.5x–4.5x`):* Detailed sprites, role silhouettes, thought/activity icons, flickering torches, scaffolds.
  - *Town & Regional Zoom (`1.0x–2.5x`):* Tactical view with compact town banners (`Name | Stage of N | War/Siege/Riot status`), armies, ships, siege lines, bridges.
  - *Grand Strategy Atlas Zoom (`0.35x–1.0x`):* Fades tiny villagers; shows bold outer **Realm Borders** (gold/high-contrast), thin internal **Vassal Borders**, collision-free **Realm/Empire Nameplates** strictly clear of top HUD & minimap, and simplified Army/Fleet/War/Mythic icons.
- **6 Map Modes:** `Terrain`, `Realms` (bold realm + thin vassal borders), `Peoples` (cultures & archetypes), `Faiths` (high-contrast curated colors, holy site stars, heresy seats), `Trade` (booming/steady/struggling heat + land/sea routes), `Unrest` (unrest/siege/revolt/plague heat) — each with a clean contextual floating legend (auto-hidden when Dilemma Cards are open!).
- **Headless PNG Verification Exporter:** `genesis_art::export_world_png(&world, &render_opts, path)` renders world atlas, zoomed street view, all 6 map modes, and sprite sheets to PNG with zero window/GPU required so Phase 3 QA can visually inspect every preset and feature!

### 5.2 Responsive Zero-Overlap CK3 HUD (`crates/genesis-app`, Fixes QA Bugs 3.1, 3.2, 3.3)
- **Typography & Palette:** Clean readable proportional UI font (`egui` default crisp sans + tabular monospace numerals) — **100% eliminates `2/3/5/8` and `C/D/G/B` pixel-font blur**. Dark slate-navy `#1B202D`, panel bg `#222838`, border `#3A4358`, gold highlight `#D4A84B`. Every Realm/Culture/Faith color picked from a curated 24-color palette enforcing relative luminance `>= 0.35` against `#1B202D`.
- **Top Bar (Auto-Responsive Flex Layout — Zero Overlap At Any Width!):**
  - Left: `Era I..IV | Y<n> <Season> D<1..8> <Phase> | Pop <N> | Towns <N>` (shrinks gracefully before ever touching center controls!).
  - Center-Right: `Prayers (badge)`, `Auto-slow on/off` (click toggles; gear opens filter popup), `Pause/Play`, `1x`, `2x`, `5x`, `10x`, `100x`.
  - Far-Right: `Places`, `History`, `Save`, `New` (opens preset picker + **Confirmation Modal** if active world!), `?` (Help & Keybinds).
  - *Inhabit Mode Banner:* Sits cleanly directly below Top Bar on top-left (`Inhabiting <Title> <Name> of <House> | Stress Bar 0–100 | Active Scheme | Camera: Follow/Free | Ascend to God Mode`) — never colliding with clamped banners!
- **Top-Center 3-Line Chronicle Ticker:** Clickable headlines jumping camera to location + `More` button. Automatically shifts/clamps away from the right-hand Inspector drawer and hides cleanly behind modal overlays (`Places`, `History`, `Dilemma Card`).
- **Off-Screen Clamped Banners Fix:** Cap to at most `2` nearby same-landmass/known banners, fading distant/other-continent banners completely so corners never pile up unreadably!
- **Bottom-Left Minimap + 6 Map Modes:** `2×3` mode buttons (`Terrain`, `Realms`, `Peoples`, `Faiths`, `Trade`, `Unrest`), crisp live world minimap with yellow viewport box, region hover tooltip, click/drag camera jump.
- **Bottom-Center Contextual Bar:** 12 God Powers in God Mode; Contextual Role Action Bar in Inhabit Mode (tooltips rendered **strictly above** the bar, never covering buttons or cards!).
- **Right Docked Inspector (`340px` wide, `egui::ScrollArea::vertical()` — fixes all scroll-clamp & truncation bugs!):**
  - *Town Inspector (5 tabs):* `Overview`, `People`, `Politics`, `Tech`, `History` — every field uses clean separators (`Port: Wooden Pier | Bridges: 0 | Tolls: 0g`), proper singular/plural helper (`plural(n, "town", "towns")`), deduplicated rows, right-edge wrapping with padding.
  - *Character Inspector (3 tabs):* `Sheet` (32×32 portrait, 3 trait pills with left-anchored tooltips, Role/House/Wealth/Ambition/Mastery bound tokens/Stress/Faith/Culture/Titles/Claims/Life Path `step X of 5`/Heirlooms & `[MYTHIC]` artifacts/Bloodline), `Details` (Family/Wards/Property/Secrets/Hooks/Typed Relations), `Mind` (16 axes + active schemes + deduplicated memories) + `Actions on [Name]` (when inhabiting someone else!) + bottom buttons (`Inhabit`, `Follow`, `★ Pin`, `Dynasty Tree`).
- **Modals & Drawers:**
  - `Places` (`Towns`, `Realms`, `Houses`, `Intrigue`, `Econ`, `Sites`, `Milestones 0/7..7/7`),
  - `History` (`Timeline`, `Dynasties` → interactive pannable **Visual Dynasty Tree** with 40px header padding below Bloodline/Legacy line, `Realms & Ages`, `Wars` deduplicated, `Faiths`, `Ruins`),
  - `Prayers`, `Dilemma Card`, `Succession Handoff`, `Save / Load` (local files + clipboard code export/import), `New World` (+ Confirmation Modal), `?` Help (`WASD`/drag pan, `Q`/`E`/scroll zoom, `Space` pause, `1–5` speeds, `H` hide HUD, `C` Chronicle, `B` cycle map modes, `M` minimap, `Esc` close drawer/unfollow).

---

## 6. Authoritative `SimDiagnostics` Invariant Suite (All 31 Forbidden Counters `== 0`)

`SimWorld::run_diagnostics(&self) -> SimDiagnostics` audits **every** Sprint 15–25 invariant PLUS **all 18 live-QA invariants** directly on the live graph (never using "undo" counters or global averages!). Every counter below is asserted `== 0` in automated 200-year headless tests across `Old World`, `Twin Continents`, `Shattered Archipelago`, `Mountain-Spine Pangaea`, `Great Riverlands`, and **immediately after `Save → Reload` at tick 0**!

| # | Counter Field (`SimDiagnostics`) | Enforced Invariant (`== 0`) | Source |
| :-: | :--- | :--- | :--- |
| 1 | `water_walking_entities` | No unembarked land actor on non-bridged water tile | Sprint 23 |
| 2 | `ships_blocked_by_islands` | No ship stuck/on-land; all ocean vessels use `SeaGraph` A* | Sprint 23 |
| 3 | `landlocked_trade_ports` | No Dock/Harbour without `is_ocean` adjacency | Sprint 18–20 |
| 4 | `puddle_fishing_camps` | No `"Fishing camp"` on dry land or `< 12`-tile puddle | Sprint 18 / QA 2.8 |
| 5 | `in_field_walk_home_aborts` | No `InFieldMission` traveler picking home eat/sleep/drink | Sprint 18 |
| 6 | `siege_breaches_by_civilians` | No civilian crossing locked besieged walls on foot | Sprint 18 |
| 7 | `stone_walls_without_masonry` | No stone walls built before `Masonry` tech unlocked | Sprint 18 |
| 8 | `unresearched_market_buildings` | No `Market` built before `Mathematics` tech unlocked | QA 2.10 |
| 9 | `unknown_cross_town_leaks` | Zero neighbor/migration/raid/faith/coalition/war leaks outside `can_towns_interact()` | Sprint 18–23 |
| 10 | `wrong_known_world_denominator` | `known_total` always `== living_towns.saturating_sub(1)` and `known <= total` | Sprint 20 / QA 2.2 |
| 11 | `early_archetypes_before_y20` | No settled Way of Life adopted in Year 1–15 / Era I unestablished camp | Sprint 20 |
| 12 | `close_or_young_divergences` | No culture divergence without distance (`>= 55`/overseas) + independence + `65` yrs | Sprint 20 |
| 13 | `nameless_entities_or_cultures` | Zero empty/`"Nameless"` cultures, people, towns, realms, or faiths | Sprint 22 |
| 14 | `duplicate_hybrid_traditions` | No Hybrid Culture repeating the same tradition twice | Sprint 24 |
| 15 | `colony_dumped_while_empty_islands_exist` | Overseas colony never joins existing city while empty charted shore exists | Sprint 23 |
| 16 | `overseas_colony_zero_tech_or_no_pier` | Every overseas colony starts with inherited Era I+II tech AND built `Wooden Pier` | Sprint 23 |
| 17 | `amphibious_landed_inside_walls` | Invading sea armies always land strictly outside enemy fortification ring | Sprint 23 |
| 18 | `amphibious_siege_without_blockade` | Every amphibious siege anchors warships to blockade enemy harbour | Sprint 23 |
| 19 | `decorative_only_mythic_sites` | Every placed Mythic Site has active live mechanical bonuses | Sprint 21 |
| 20 | `duplicate_mythic_artifacts` | Each of the 16 unique Mythic Artifacts exists at most once per world | Sprint 21 |
| 21 | `living_ashes_relics` | Zero `"Ashes/Bones of <X>"` relics for living characters | Sprint 21 |
| 22 | `imprisoned_own_faith_leader` | Zero heresy arrests for town's/ruler's own official faith or its Head of Faith | Sprint 25 |
| 23 | `self_vassal_or_stale_vassal_king_titles` | Acyclic `TitleGraph`; no monarch listed as own vassal; no stale Vassal King title | Sprint 24 / QA 1.3 |
| 24 | `crown_domain_and_vassal_conflict` | No Crown Domain town with separate vassal chief/duchy or inside Independence Faction | Sprint 25 / QA 2.7 |
| 25 | `archon_or_ruler_misclassified_bar` | Every sitting Archon/Mayor/High Priest/Duke/King/Emperor gets Ruler Role Bar | QA 1.2 |
| 26 | `ruler_or_priest_doing_tenant_labor` | Zero Rulers/Mayors/Regents/Clergy/LandedNobles doing tenant or menial farm labor | Sprint 24 / QA 2.6 |
| 27 | `exiled_inside_banishing_town` | Zero banished characters entering or working inside `banished_from` town | Sprint 24 |
| 28 | `boom_during_crisis_or_wrong_econ_cause` | Zero `[BOOM]`/`[PROSPEROUS]` during Siege/Revolt/Riot/Debt; cause text matches actual terms | Sprint 19 / QA 2.3 |
| 29 | `war_score_desync_truce_overlap_or_revolt_12yr` | Single `score_for()` (in `-100..=100`, no `-0`); zero active war + truce overlap; zero prisoner/12yr re-rebellion; zero bloodless 0–0 battles; zero slain+captured | Sprint 19–25 / QA 2.4–2.5 |
| 30 | `contradictory_era_gear_milestone_step_or_weather` | Accurate Era requirement text; unified `Tier 0..3` gear; `milestones <= 7` monotonic; Life Path `5` steps consistent; weather matches current `Season`; zero `0 converts` spam; zero Y1 D1 `"Camp of 0"` | QA 2.1, 2.10–2.12, 3.2–3.3 |
| 31 | `post_load_state_or_metadata_mismatch` | Immediate tick-0 post-load check: identical world hash, Wars count, Milestones, Geography Preset name, Auto-Slow toggle, and 0 diffs resuming +10 yrs | Sprint 6.5–25 / QA 1.4 |

**Plus Organic Liveness Assertions (Verified `> 0` across 200-year runs):**
- `starting_ancestral_cultures >= 2`, `living_faiths >= 3`, `distinct_ways_of_life >= 4`, `sacred_city_share <= 45%`, `sieges_fallen >= 3`, `de_jure_duchies_created >= 2`, `de_jure_empires_cemented >= 1`, `ai_traitor_revocations >= 1`, `active_ai_schemes > 0`, `army_field_camps > 0`, `overseas_colonies_on_new_world >= 2`, `mythic_delves_completed >= 5`, `mythic_artifacts_changed_hands >= 3`, `world_omens >= 2`, `personal_unions_formed` & `higher_gear_win_rate > 0.55`, `child_illegal_actions == 0`, `bloodless_conquest_adventures == 0`, `multi_faction_members == 0`, `headless_realms == 0`, `dual_capital_rulers == 0`, `orphaned_dangling_ids == 0`.

---

## 7. Authoritative Rust Module & Crate Layout (`crates/`)

```text
genesis-sim/
├── Cargo.toml                           # Workspace manifest + disk/speed profiles
├── docs/
│   └── DESIGN_AND_ARCHITECTURE.md       # THIS FILE (Authoritative spec)
└── crates/
    ├── genesis-sim/
    │   ├── Cargo.toml                   # deps: serde, serde_json, bincode
    │   ├── src/
    │   │   ├── lib.rs                   # Public crate exports + SimWorld facade
    │   │   ├── id.rs                    # All 24 typed Copy/Ord/Serde newtype IDs
    │   │   ├── rng.rs                   # Deterministic SplitMix64 + Xoshiro256StarStar SimRng
    │   │   ├── types.rs                 # Shared core enums & structs (Clock, Season, Traits, Mind, Goods, TechId, SiteKind, ArtifactKind, Commands, Snapshots)
    │   │   ├── topology.rs              # Precomputed landmass_id, water_body_id, is_ocean, SeaGraph A*, RoadGraph, outer_landing_tiles
    │   │   ├── worldgen.rs              # All 11 Geography Presets, BiomeRegions, Mythic Site placement, >=2 ancestral cultures, Y1 D1 synced init
    │   │   ├── climate.rs               # Multi-year climate cycles, season-locked weather, biome hazards (floods/storms/avalanches/predators)
    │   │   ├── economy.rs               # 15-commodity production, closed-loop conserved coin, Sovereign Debt, Land Tenure, 6-tier Economy w/ Hard Caps
    │   │   ├── buildings.rs             # 3-tier building multiplicity, Scaffolds, 6 Great Works, Roads/Bridges, Ecological Pressure, Historical Ruins
    │   │   ├── demography.rs            # Local carrying-capacity births, aging, health, firewood, refugee flows, overcrowding emigration
    │   │   ├── trade.rs                 # Physical land caravans, sea trade cogs, bridge/pass tolls, market price discovery, rumor propagation
    │   │   ├── tech.rs                  # 27 techs (Era I-IV), experiential discovery, trade diffusion, Dark Age regression, EraRequirementCheck, 4 Power Blocs & Ways of Life
    │   │   ├── titles.rs                # Single-Source-of-Truth TitleGraph (Barony->Duchy->Kingdom->Empire), De Jure Drift, Cementation, Tenure Loyalty, Personal Unions
    │   │   ├── people.rs                # Mutually exclusive SocialRole + ActivityMode, atomic on_person_died, 16-axis Mind, Opinions/Ties, Stress/Mental Breaks, Wards/Hostages, House Memory/Feuds, Social Mobility Ladder
    │   │   ├── politics.rs              # 4 Unified Factions, 5-Seat Councils, Feudal Contracts, Regencies, Laws, Traitor Revocation, Non-State Actors (Guilds, Orders, Landless Camps)
    │   │   ├── culture_faith.rs         # Slow distance-driven Culture divergence/hybridization, Organic Faiths, Head of Faith, Heresies/Syncretism, Relics, Self-Faith Heresy Guard
    │   │   ├── diplomacy.rs             # Universal can_towns_interact() gate, Delayed Carrier Intel & Rumors, Pacts, Envoys, Peaceful Expansion, 16-Axis Macro AI
    │   │   ├── intrigue.rs              # 6 Secret types, Expose/Blackmail (Weak/Strong Hooks), Multi-Stage Schemes + NPC Agents + Spymaster counter-intrigue
    │   │   ├── war.rs                   # Single-Source-of-Truth WarLedger & TruceLedger, Pooled Multi-Town Levies, 3-Pillar Armies, 4 Gear Tiers, 2-Phase Clash->Pursuit, Ransoms
    │   │   ├── siege.rs                 # Hard Siege lockdowns, Granary stores, Starvation/Siege Plague/Bread Riots, Open-Harbour Sea Supply vs Naval Blockades, Siege Engines
    │   │   ├── maritime.rs              # Persistent Ship stock, SeaGraph A* navigation, Naval Battles, Corsairs, Sector Sea Exploration, Overseas Colonies & Colonial Maturation
    │   │   ├── travel.rs                # Unified inField traveler self-sufficiency (rations, field camps, foraging, foreign hospitality) + Exile banishment survival
    │   │   ├── plague.rs                # Carrier-driven epidemics, acquired immunity, Apothecary/Quarantine mitigation, Skilled Refugee Brain Drain
    │   │   ├── mystic.rs                # All 12 Mythic Sites live hooks, 16 Unique Mythic Artifacts, Delving + Patron Sponsorship, World Omens, Child of Prophecy, Bloodlines
    │   │   ├── chronicle.rs             # Causal Chronicle (Why/Sparked/LedTo), Named Wars, Named Ages, Character Epitaphs, 7-bit Milestones, Peacetime Gatherings
    │   │   ├── god_mode.rs              # 12 God Powers + Interactive Prayers & Divine Favour Pantheon
    │   │   ├── inhabit.rs               # Role Bar classifier, 39 Targeted NPC Interactions, 4x 5-Step Life Paths, Dilemma Cards, Succession Handoff, Watchlist & Auto-Slow
    │   │   ├── world.rs                 # SimWorld aggregate struct + unified phase/day/season/year orchestrator + PlayerCommand dispatch
    │   │   ├── save.rs                  # Lossless serde_json + bincode Save/Load + deterministic state hash + post-load sync
    │   │   └── diagnostics.rs           # All 31 forbidden invariants + liveness metrics + formatting/pluralization audits
    │   └── tests/
    │       └── sim_invariants.rs        # 200-yr headless runs across presets, Save->Reload->Resume 10yr bit-exact test, speed benchmark
    ├── genesis-art/
    │   ├── Cargo.toml                   # deps: genesis-sim, png
    │   └── src/
    │       ├── lib.rs                   # Public ArtEngine + RenderOptions + export_png API
    │       ├── palette.rs               # 4 Seasonal terrain palettes + curated 24-color high-contrast Realm/Faith/Culture palette (luminance >= 0.35)
    │       ├── tiles.rs                 # Procedural 16x16 terrain, autotiled coast/rivers/walls/water-gates, roads, bridges, fields, pastures, ruins
    │       ├── sprites.rs               # Procedural 16x16 buildings, scaffolds, villagers (atomic body+role silhouettes), ships, siege engines, 12 Mythic Sites
    │       ├── portraits.rs             # Procedural 32x32 Character Portraits (genetics, age, crown/mitre/helm/hood, mood)
    │       └── renderer.rs              # Fast RGBA framebuffer renderer: 3-tier semantic zoom, 6 map modes, warm torchlight pass, clean weather, minimap, PNG writer
    └── genesis-app/
        ├── Cargo.toml                   # deps: genesis-sim, genesis-art, eframe, egui, serde_json
        └── src/
            ├── main.rs                  # Native eframe::run_native launcher + WASM entry stub + clean dark slate-navy/gold egui theme
            ├── app.rs                   # GenesisApp state, fixed-budget 1x..100x tick loop, camera pan/zoom, hit-testing, hotkeys, GPU NEAREST texture upload
            ├── hud.rs                   # Responsive Top Bar, Inhabit Banner, 3-line Chronicle Ticker, Bottom-Left Minimap + 6 Modes, Bottom Contextual God/Role Bar, Watchlist chip
            ├── inspector.rs             # Docked Right Panel: 5-tab Town Inspector + 3-tab Character Inspector + Targeted NPC Actions + Opinion Tooltip
            ├── modals.rs                # Places (7 tabs), History (6 tabs), Prayers, Dilemma Card, Succession Handoff, Save/Load, New World + Confirmation Modal, Help `?`
            └── dynasty_tree.rs          # Interactive pannable/zoomable Visual Dynasty Tree (orthogonal links, 32x32 portraits, crowns, bloodline header with 40px gap)
```

---

## 8. Phase 2 Parallel Swarm File-Ownership Matrix (Zero File Collisions)

To build cleanly at maximum parallel velocity, Phase 2 executes in **two fast waves**:
- **Wave 2A (Bootstrap Schema — 1 tiny fast step, ~2 min):** `@sim-core` writes workspace `Cargo.toml`, all 3 crate `Cargo.toml`s, and the **shared immutable type contracts** (`crates/genesis-sim/src/{id.rs, rng.rs, types.rs, world.rs}` skeleton with sub-module traits/hooks) so `cargo check --workspace` passes immediately.
- **Wave 2B (6 Parallel Workers — 100% Disjoint File Ownership!):**

| Worker Name | Exclusive File Ownership (TOUCH NOTHING ELSE) | Core Responsibilities |
| :--- | :--- | :--- |
| **`sim-world`** | `crates/genesis-sim/src/{topology.rs, worldgen.rs, climate.rs, economy.rs, buildings.rs, demography.rs, trade.rs, tech.rs}` | 11 Geography Presets, Precomputed Topology + `SeaGraph`/`RoadGraph`, Climate & Biome Hazards, 15-Commodity Closed-Loop Economy & Conserved Coin, Land Tenure, 3-Tier Buildings & Scaffolds & Great Works & Ruins, Demography, Trade/Tolls, 27 Techs + Dark Ages + 4 Power Blocs |
| **`sim-politics`** | `crates/genesis-sim/src/{titles.rs, people.rs, politics.rs, culture_faith.rs, diplomacy.rs, intrigue.rs}` | Single-Truth `TitleGraph` (De Jure Drift/Cementation, Tenure, Personal Unions), Mutually Exclusive `SocialRole`/`ActivityMode` + Atomic `on_person_died`, 16-Axis Mind & Opinions & Stress & Wards & House Memory, 4 Unified Factions + 5-Seat Council + Contracts + Regencies + Non-State Actors, Cultures & Faiths & Self-Faith Guard, Universal `can_towns_interact()` + Carrier Intel, Secrets/Hooks/Multi-Stage Schemes |
| **`sim-war-mystic`** | `crates/genesis-sim/src/{war.rs, siege.rs, maritime.rs, travel.rs, plague.rs, mystic.rs, chronicle.rs, god_mode.rs, inhabit.rs}` | Single-Truth `WarLedger`/`TruceLedger`, Pooled Levies, 3-Pillar Armies, 4 Gear Tiers, 2-Phase Battles & Ransoms, Hard Sieges & Blockades, Persistent Ships & Naval Battles & Colonies, `inField` Self-Sufficiency & Exile, Carrier Plagues & Brain Drain, All 12 Mythic Sites + 16 Artifacts + Delving + Omens + Prophecies + Bloodlines, Causal Chronicle + Named History + 7 Milestones + Peacetime Gatherings, 12 God Powers + Prayers, Inhabit Agency + 39 Targeted Interactions + 4×5-Step Life Paths + Dilemmas |
| **`sim-integrator`** | `crates/genesis-sim/src/{lib.rs, world.rs, save.rs, diagnostics.rs}`, `crates/genesis-sim/tests/sim_invariants.rs` | Wires all domain systems into `SimWorld`'s unified phase/day/season/year tick loop & `PlayerCommand` bus, lossless `Save`/`Load` + bit-exact state hash, full 31-counter `SimDiagnostics` suite, and 200-year headless integration/benchmark test suite |
| **`art-engine`** | `crates/genesis-art/**` | Complete procedural 16×16 tile/building/scaffold/wall/villager/ship/siege/Mythic-Site pixel atlas, 32×32 procedural Character Portraits, 3-tier semantic zoom + 6 map modes + warm night torchlight + clean weather software framebuffer renderer, and headless PNG exporter + art unit tests |
| **`app-ui`** | `crates/genesis-app/**` | Native `eframe 0.31` (`glow`) + `egui 0.31` desktop app: 60 FPS `NEAREST` GPU world canvas, smooth Street↔Atlas camera & hit-testing, responsive zero-overlap CK3 HUD, Top Bar, Chronicle Ticker, Minimap + 6 Modes, 12 God Powers / Contextual Role Action Bars, 5-tab Town & 3-tab Character Inspectors, Targeted NPC Menu, Places/History/Prayers/Dilemma/Handoff/Save/New+Confirm/Help modals, and interactive Visual Dynasty Tree |

### Phase 3 — Adversarial Verification & Visual QA Loop (`verify → test → analyse`)
Once Wave 2B compiles cleanly:
1. **`verifier` (Independent QA Engineer — never the author!):**
   - Runs `cargo test --release -p genesis-sim` asserting **all 31 `SimDiagnostics` forbidden counters `== 0`**, **all organic liveness counters `> 0`**, **200-year runtime `< 5.0 s`** across `Old World`, `Twin Continents`, `Shattered Archipelago`, `Mountain-Spine Pangaea`, and `Great Riverlands`, and **bit-exact `Save → Reload → Resume 10 Years`** (`0` diffs, tick-0 metadata preserved).
   - Exports headless PNG renders via `genesis-art` (Street View Day & Night Torchlight, Atlas View, all 6 Map Modes, Siege + Harbor Blockade, Mythic Sites, Dynasty Portrait Sheet) and **visually inspects every PNG** using `read_file` to catch any visual/sprite/palette glitches!
   - Launches `genesis-app.exe` in a real native smoke check verifying clean startup, zero panics, responsive rendering, and clean exit.
   - Reports every discrepancy back to the exact owning worker to fix until **100% green**.

---

## 9. Shared Cross-Crate API Contract Summary

To ensure `art-engine` and `app-ui` can build in parallel with `sim-world`/`sim-politics`/`sim-war-mystic`, `crates/genesis-sim/src/types.rs` + `world.rs` expose these stable read/write surfaces from Wave 2A:
- `SimWorld::new(seed: u64, preset: WorldPreset, starting_camps: u8) -> Self`
- `SimWorld::step_phase(&mut self)` / `SimWorld::step_days(&mut self, days: u32)` / `SimWorld::step_years(&mut self, years: u32)`
- `SimWorld::execute(&mut self, cmd: PlayerCommand) -> CommandResult`
- `SimWorld::to_json_save(&self) -> Result<String, SaveError>` / `SimWorld::from_json_save(s: &str) -> Result<Self, SaveError>` (+ `to_binary_save` / `from_binary_save` via `bincode`)
- `SimWorld::state_hash(&self) -> u64` (deterministic FNV-1a / SipHash-independent digest over canonical fields for bit-exact save verification!)
- `SimWorld::run_diagnostics(&self) -> SimDiagnostics`
- `SimWorld::get_targeted_interactions(&self, actor: PersonId, target: PersonId) -> Vec<InteractionOption>`
- `SimWorld::get_opinion_breakdown(&self, from: PersonId, to: PersonId) -> OpinionBreakdown`
- `SimWorld::era_check(&self, town: TownId) -> EraRequirementCheck`
- `SimWorld::war_score_for(&self, war: WarId, realm: TitleId) -> i32`
- `SimWorld::known_world_counts(&self, town: TownId) -> (usize, usize)` (always `(known_living_other, total_living_other)`)
- `SimWorld::inhabit_role_bar_kind(&self, person: PersonId) -> RoleBarKind` (`ChildLocked`, `Ruler`, `Noble`, `Clergy`, `CommonerBurgher`, `LandlessCamp`)
- Helper `genesis_sim::text::plural(n: usize, singular: &str, plural: &str) -> String` used across ALL simulation logs and UI strings so `"1 towns"` / `"1 raiders"` / `"1 years"` never occur!
