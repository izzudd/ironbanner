# Build & Multi-Agent Delegation Protocol (`BUILD.md`)

This project is built through a **three-tier agent hierarchy**. Every agent operating in this repository follows its assigned role and hands off work through explicit, verifiable boundaries.

---

## 1. Agent Hierarchy & Responsibilities

| Tier | Agent / Model | Role & Ownership |
| :--- | :--- | :--- |
| **Orchestrator** | **`qwen4-max`** | Owns phase progression across [TASKS.md](TASKS.md). Sets the active phase, defines cross-module interfaces/contracts, dispatches phase work to **`hermes`**, runs end-of-phase acceptance checks (`cargo test`, `cargo build`, playtest checklist), and updates `TASKS.md`. |
| **Builder** | **`hermes`** | Owns execution of the assigned phase. Breaks each phase into **small, disjoint work packets** and **delegates implementation jobs to a pool of `deepseek 4.1 flash` workers in parallel**. Reviews worker output, wires integration glue, resolves compiler/test errors, and hands a green build back to **`qwen4-max`**. |
| **Workers** | **`deepseek 4.1 flash`** (pool) | Fast, scoped implementation workers. Each worker receives **one self-contained work packet** with explicit file ownership, exact Rust types/signatures, and a concrete completion criterion. Implements its slice cleanly and returns a concise summary + verification output. |

---

## 2. Rules for the Builder (`hermes`)

1. **Delegate by default**: For any phase with 2+ independent files or modules, `hermes` decomposes the work and fans it out to parallel `deepseek 4.1 flash` workers. `hermes` writes code directly only for tiny integration glue (e.g., wiring `mod` exports in `src/lib.rs` / `src/main.rs`) or fixing cross-file integration mismatches.
2. **Lock interfaces first**: Before fanning out workers in a phase, `hermes` ensures shared structs/enums/traits (e.g., `src/data/*.rs` or `src/sim/events.rs`) exist on disk so every `deepseek 4.1 flash` worker compiles against the exact same contract.
3. **Disjoint file ownership**: Every concurrent `deepseek 4.1 flash` worker owns a **non-overlapping set of files**. Never assign two parallel workers to edit the same file.
4. **Right-sized packets**: Keep each `deepseek 4.1 flash` packet focused (1–3 files, one clear responsibility) so workers complete reliably on the first pass without context drift.
5. **Integrate and verify**: After workers return, `hermes` runs `cargo test` and `cargo build` (and `cargo clippy --all-targets` when available). If a worker's slice fails compilation or tests, `hermes` either dispatches a targeted fix packet to `deepseek 4.1 flash` with the exact compiler error or patches minimal glue directly.

---

## 3. Work Packet Format (`hermes` → `deepseek 4.1 flash`)

Every job delegated to a `deepseek 4.1 flash` worker must include these five fields:

```markdown
### Task ID: <e.g., 1.5 Combat System>
- **Owned Files**: Exact paths this worker creates/edits (e.g., `src/sim/combat.rs`).
- **Read-Only Context**: Exact files/sections to read (e.g., `SPEC.md §3.5`, `src/sim/unit.rs`, `src/sim/events.rs`).
- **Contract**: Public structs, function signatures, and invariants required by callers.
- **Implementation Requirements**: Bullet list of exact behaviors and edge cases.
- **Completion Criterion**: Checkable command/assertion (e.g., `cargo test sim::combat` passes with 0 warnings).
```

---

## 4. Phase-by-Phase Parallel Fan-Out Map

Use this map to decide what runs serially vs. what **`hermes`** fans out in parallel to **`deepseek 4.1 flash`** workers:

### Phase 0: Bootstrap *(Serial — 1 worker)*
- **Worker A (`deepseek 4.1 flash`)**: `0.1–0.3` — Verify/install Rust (`rustup`), create `Cargo.toml`, minimal `src/main.rs` window.
- **Gate**: `cargo build` succeeds and opens a `1280×720` window on macOS ARM64.

### Phase 1: Data & Pure Simulation *(Contract → Parallel Fan-Out → Integrate)*
- **Step 1 (Serial contract)**: `1.1` — Define `src/data/*.rs` structs and `src/sim/events.rs` + `src/sim/unit.rs` core types.
- **Step 2 (Parallel `deepseek 4.1 flash` fan-out)**:
  - **Worker A**: `1.2` — Author `assets/data/factions.ron` (6 factions × 6 units).
  - **Worker B**: `1.3` — Author `assets/data/upgrades.ron` & `assets/data/campaign.ron` (18 territories).
  - **Worker C**: `1.4` — Implement `src/sim/deployment.rs` (cooldowns, cadence, `Q` Charge waves).
  - **Worker D**: `1.5` — Implement `src/sim/combat.rs` (targeting, reach/stacking, armor, knockback).
  - **Worker E**: `1.6` — Implement `src/sim/projectile.rs` (ballistics + Siege `lane ± 1` splash).
- **Step 3 (Integrate & Test)**: `1.7–1.8` — Wire `src/sim/mod.rs` (`BattleState::step`) and full headless `cargo test` suite.
- **Gate**: `cargo test` green (all RON + combat + charge + breach tests pass).

### Phase 2: Battlefield Renderer, Controls & HUD *(Parallel Fan-Out → Integrate)*
- **Parallel `deepseek 4.1 flash` fan-out**:
  - **Worker A**: `2.1–2.2` — `src/render/mod.rs` (1280×720 camera) & `src/render/assets.rs` (texture loader + ink-silhouette fallbacks).
  - **Worker B**: `2.3` — `src/render/battlefield.rs` (backdrop, 8 lanes, depth-sorted units, projectiles).
  - **Worker C**: `2.4` — P1 keyboard/mouse input mapper → `Vec<PlayerCommand>`.
  - **Worker D**: `2.5` — `src/render/hud.rs` (Territory Control Bar, timer, Charge gauge, 6 unit cards).
- **Gate**: Interactive playable battle in `cargo run` at 60 FPS with `WASD` + `Space` + `Q` + `Tab`.

### Phase 3: Tactical AI, Skirmish & 2P Duel *(Parallel Fan-Out)*
- **Worker A**: `3.1–3.2` — `src/sim/ai.rs` (threat scoring, counters, 3 difficulties) + headless AI-vs-AI test.
- **Worker B**: `3.3` — P2 local hotseat input mapper (`Arrows` + `Enter` + `/`).
- **Worker C**: `3.4` — Main Menu (`title_banner.png`) & Quick Skirmish setup screen in `src/render/screens.rs` + `src/app.rs`.
- **Gate**: `cargo test test_ai_vs_ai` passes; Skirmish and 2P Duel both playable end-to-end.

### Phase 4: Conquest Campaign & Upgrade Forge *(Parallel Fan-Out → Integrate)*
- **Worker A**: `4.1` — `src/data/save.rs` (atomic JSON save/load + roundtrip unit test).
- **Worker B**: `4.2–4.3` — Faction Select & interactive 18-territory World Map (`world_map.png`).
- **Worker C**: `4.4–4.5` — War Camp Upgrade Forge, Post-Battle Summary, and Campaign Victory Chronicle.
- **Gate**: Full campaign loop persists across restart; `cargo test` green.

### Phase 5 & 6: Polish, Audio, Balance & Release *(Parallel Fan-Out → Final Gate)*
- **Worker A**: `5.1` — `src/render/vfx.rs` (hit-flash, slash arcs, trails, craters, screen shake).
- **Worker B**: `5.2` — `assets/audio/*.wav` generation script + `src/audio/mod.rs` with `M` mute toggle.
- **Worker C**: `6.1` — Automated `6×6` AI matchup balance test & `factions.ron` tuning.
- **Final Gate (`qwen4-max` acceptance)**: `cargo test`, `cargo build --release`, and interactive verification of Campaign, Skirmish, and Local 2-Player Duel at 60 FPS on Apple Silicon macOS.

---

## 5. Escalation & Handoff Protocol

- **`deepseek 4.1 flash` → `hermes`**: Report (1) files modified, (2) command output of the completion criterion, and (3) any contract mismatch or blocker immediately—do not guess across module boundaries.
- **`hermes` → `qwen4-max`**: Report phase completion only after all phase gates pass (`cargo test` green, zero build errors), with a brief summary of verified behavior and any spec clarifications needed before the next phase.
