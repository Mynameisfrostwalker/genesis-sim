# Genesis: Civilisation Simulator — Workspace Rules & Agent Routing Policy

## 1. Core Codebase & Build Invariants (Zero-Waste Guardrails)
- **Strict Determinism (`genesis-sim`):** Never iterate over `HashMap` or `HashSet` in `crates/genesis-sim`. Use `Vec`, `BTreeMap`, and `BTreeSet` exclusively so `1x == 100x` `state_hash()` and binary save/reload parity stay 100% bit-exact.
- **Windows Cargo Toolchain:** Always prefix shell Cargo commands with:
  `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH";`
  Keep `llvm-mingw\bin` off `PATH`, and **never** run `cargo clean` (avoids costly full rebuilds).
- **Crate Boundaries:** `genesis-sim` (pure deterministic simulation & diagnostics) -> `genesis-art` (pixel-art renderer, sprites, palettes) -> `genesis-app` (`eframe`/`egui` desktop UI).

---

## 2. Subagent Model Routing & Credit-Control Policy (Gemini 4 Three-Seat Architecture)

One agent, three seats — **Neon plans and judges, Hydrogen/Helium runs the scoped steps, Carbon takes the deep job** — preceded by Tier 0 local shell checks and Tier 1 log compression. Always pick the **lowest capable tier**.

### Model Tiers

| Tier | Seat / Custom Agent | Model & Thinking Level | Use For |
|---|---|---|---|
| **Tier 0** | **Direct Shell / Scripts (No Subagent)** | `0` LLM tokens | `cargo fmt --check`, `cargo clippy`, `cargo check`, narrow `cargo test`, ripgrep/`Select-String`, file counts, deterministic scripts. Never spend LLM tokens on deterministic shell checks. |
| **Tier 1** | **`@log-summarizer`** | `flash_lite` (`gemini-3.5-flash-lite`) or `Gemini Hydrogen (Low)` | Compressing verbose compiler/playtest logs (`<= 15` lines grouped by `file:line` + error code), extracting telemetry metrics, bulk JSON/flavor text, trivial single-file mechanical renames/comments. |
| **Tier 2** | **`@codebase-explorer`** / **`@test-runner`** | `Gemini Helium (Low/Medium)` or `Gemini Hydrogen (Low)` | Read-only module/dependency/invariant mapping (`<= 25` lines, exact `file:line`, flagging `sim_invariants` & `wave1_to_4_regressions`), running narrowest-first `cargo test` filters and returning compact Pass/Fail/Seed/Tick summaries. |
| **Tier 2.5** | **`@scoped-worker`** *(Parallel Step Worker)* | `Gemini Hydrogen (Medium)` for coding/tool turns (`High` for trickier module steps; `$1.50/$7.50`) | Executing **one scoped step** from Neon's plan on an explicit disjoint file list with an acceptance check (isolated UI/HUD panels, single-module features, writing regression tests). Stops if a tool call fails twice. |
| **Tier 3** | **Primary Planner & Verifier** | `Gemini Neon (High)` (`Medium` routine, `XHigh` hardest multi-file; `$3/$15`) | Writing numbered 3–6 step plans (owner, owned files, proof check), multi-file interconnected simulation mechanics (economy, demography, trade, diplomacy, war/pathfinding), cross-module refactors, judging worker results (`pass` or `revise` with exact fix). |
| **Tier 4** | **`@arch-debugger`** *(Escalation Only)* | `Gemini Carbon (Medium)` (`High` for deep multi-file architecture; `$4/$20` — **no `XHigh`**) | Emergent late-game simulation bugs (economy collapse, `1x` vs `100x` desyncs, subtle AI loops), core architectural redesigns, or root-cause debugging **only** on the single step Neon marks hardest or after Tier 3 fails twice. |

> **Gemini 4 API/Config Note:** On `gemini-4-neon`, `gemini-4-hydrogen`, and `gemini-4-carbon`, never use `MINIMAL` thinking or `thinking_budget` (invalid / HTTP 400). Valid thinking levels: `LOW`..`XHIGH` on Neon & Hydrogen; `LOW`..`HIGH` on Carbon.

---

## 3. Mandatory Anti-Waste & Orchestration Rules

1. **Tier 0 First:** Run fast local checks (`cargo check`, narrow `cargo test`, `Select-String`) directly before spawning any subagent.
2. **Scoped Plans (3–6 Steps):** When planning multi-step work, write 3–6 numbered steps naming for each step: (a) the owner (`@scoped-worker`, `@test-runner`, etc.), (b) the exact files it may touch, and (c) the deterministic check that proves it done.
3. **Cascade Cheap, Don't Overshoot:** Delegate log compression to `@log-summarizer` (Tier 1), lookups/test runs to `@codebase-explorer` / `@test-runner` (Tier 2), and scoped coding steps to `@scoped-worker` on `Gemini Hydrogen (Medium)` before using Neon/Carbon. Escalate up one tier only if verification fails twice.
4. **Compress Before Escalating:** Never pass raw multi-thousand-line logs or full unrelated files to Tier 3 (`Neon`) or Tier 4 (`@arch-debugger` / `Carbon`). Always summarize the reproduction, failing invariant, and exact `file:line` range (`<= 25` lines) via Tier 1/2 first. Never assign Tier 4 (`Carbon`) on a first attempt unless explicitly requested by the user or marked as the single hardest architectural design step.
5. **Minimal Structured Return Payloads:** Every subagent must return only: (a) `files_changed` (or `file:line` refs), (b) key decisions/findings (`<= 10–25` lines), and (c) compact `commands_run` + pass/fail check output. Never dump full file contents into the orchestrator's context. If a worker's tool call fails twice, it must stop immediately and report the error.
6. **Disjoint File Ownership (No Parallel Shared-State Edits):** Tier 1/2 read-only subagents may run in parallel freely, and parallel `@scoped-worker` agents may run simultaneously **only** on strictly disjoint file sets. Never run parallel write agents on overlapping simulation files.
7. **Required Dispatch Justification:** Before spawning any subagent (via `invoke_subagent` or `/swarm`), output one line justifying the tier and model choice:
   `[DELEGATE] role=<name> | model=<model_id> | thinking=<level> | reason=<1-line complexity justification>`
