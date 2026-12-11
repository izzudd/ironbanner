# IRONBANNER: Call to War — Technical Architecture & Implementation Plan (`PLAN.md`)

---

## 1. Technology Stack & Rationale

| Layer | Choice | Version | Why |
| :--- | :--- | :--- | :--- |
| **Language** | Rust (Edition 2024 / 2021) | Latest stable via `rustup` | Memory safety, zero-cost abstractions, native Apple Silicon speed. |
| **Game Framework** | `macroquad` (`features = ["audio"]`) | `0.4.16` | Fast cold & incremental compiles (~3–5s), native Metal/OpenGL on macOS ARM64, clean immediate-mode 2D rendering, built-in keyboard/mouse/audio/texture APIs—zero ECS boilerplate overhead. |
| **Data Formats** | `ron` + `serde` | `0.8` / `1.x` | Human-readable data files for all 6 factions, 36 units, 18 territories, and 6 maps—balance tweaks require zero recompilation. |
| **Persistence** | `serde_json` | `1.x` | Clean, inspectable campaign save file (`save.json`). |
| **Determinism** | `rand` (`small_rng`) | `0.8` | Seedable deterministic battle RNG so headless tests and AI simulations are 100% reproducible. |

> **Why `macroquad` instead of `bevy`?**  
> For a 2D lane-strategy game with a tight, fixed-timestep simulation, `macroquad` lets us keep the entire game simulation in **pure, engine-independent Rust** (`src/sim/`). This yields instant compile cycles, trivial `cargo test` headless battle verification (simulating an entire 3-minute battle in <2 ms), and direct pixel-accurate control over 2D sprite animation, depth sorting, and parchment UI.

---

## 2. Repository & Module Architecture

```text
warlords.rs/
├── Cargo.toml
├── SPEC.md
├── PLAN.md
├── TASKS.md
├── assets/
│   ├── data/
│   │   ├── factions.ron          # 6 factions × 6 units (stats, roles, unlock costs)
│   │   ├── campaign.ron          # 18 territories, map coordinates, adjacency graph, enemy presets
│   │   └── upgrades.ron          # 5 global upgrades × 10 levels (campaign AI capped at Lv 4)
│   ├── ui/
│   │   └── title_banner.png      # Illuminated woodcut title backdrop
│   ├── maps/
│   │   └── world_map.png         # The Shattered Marches campaign continent map
│   ├── backgrounds/
│   │   ├── sunlit_causeway.png   # Crownlands battlefield
│   │   ├── whispering_canopy.png # Whisperwood battlefield
│   │   ├── frostbite_gorge.png   # Frostfang battlefield
│   │   ├── basalt_bridge.png     # Cragspire battlefield
│   │   ├── marrowfen_marsh.png   # Marrowfen battlefield
│   │   └── obsidian_gate.png     # Caldera battlefield
│   ├── sprites/
│   │   ├── iron_crown_units.png  # 6-unit sprite sheet (and/or individual frames)
│   │   ├── frostfang_units.png
│   │   └── ... (remaining factions + fallback vector/shape renderer)
│   └── audio/
│       └── *.wav                 # Synthesized or sampled SFX (warhorn, clash, bow, breach, click)
└── src/
    ├── main.rs                   # Macroquad window config, main loop, fixed-timestep accumulator
    ├── app.rs                    # Top-level AppState machine (Menu, Campaign, Forge, Battle, Victory)
    ├── data/
    │   ├── mod.rs                # Data registry loader (factions, units, territories, upgrades)
    │   ├── faction.rs            # FactionDef, UnitDef, WeaponKind, UnitRole
    │   ├── campaign.rs           # TerritoryDef, BiomeId, CampaignGraph
    │   └── save.rs               # CampaignSave JSON load/save
    ├── sim/                      # PURE ENGINE-AGNOSTIC SIMULATION (zero macroquad imports!)
    │   ├── mod.rs                # BattleState, fixed-timestep tick(dt), BattleOutcome
    │   ├── unit.rs               # UnitEntity, UnitAnimState, combat stats, upgrade application
    │   ├── combat.rs             # Lane targeting, reach/stacking, armor formula, knockback
    │   ├── projectile.rs         # Ballistic arrows, fireballs, siege boulders + splash
    │   ├── deployment.rs         # Per-unit cooldowns, global cadence, Q Charge Wave spawner
    │   ├── ai.rs                 # Lane threat evaluator, counter-unit picker, 3 difficulty tiers
    │   └── events.rs             # SimEvent enum (Hit, Kill, Breach, Charge, ProjectileFired) for VFX/SFX
    ├── render/
    │   ├── mod.rs                # Logical 1280×720 camera & aspect-ratio letterboxing
    │   ├── assets.rs             # Texture & SFX manager with graceful procedural fallbacks
    │   ├── battlefield.rs        # Biome backdrop, 8-lane highlights, depth-sorted units, projectiles
    │   ├── vfx.rs                # Hit-flash, slash arcs, dust puffs, screen shake, floating gold
    │   ├── hud.rs                # Territory Control Bar, unit cards + cooldowns, Charge gauge, timer
    │   └── screens.rs            # Main Menu, Faction Select, World Map, Upgrade Forge, Victory/Defeat
    └── audio/
        └── mod.rs                # Event-driven SFX player consuming SimEvent queue
```

---

## 3. Key Architectural Patterns

### 3.1 Pure Simulation + Event Queue (`src/sim/`)
- `BattleState::step(&mut self, dt: f32, p1_cmds: &[PlayerCommand], p2_cmds: &[PlayerCommand]) -> Vec<SimEvent>`
- **Zero rendering dependencies**: `src/sim/` never imports `macroquad`.
- **Fixed Timestep**: `main.rs` accumulates frame `dt` (clamped at `0.05s`) and ticks `BattleState::step(1.0 / 60.0, ...)` deterministically.
- **Event-Driven Juice**: Whenever combat resolves a hit, kill, arrow shot, siege explosion, breach, or Charge wave, `sim/` pushes a `SimEvent`. Both `render/vfx.rs` and `audio/mod.rs` consume these events to spawn particles, trigger screen shake, and play sounds—keeping simulation logic 100% pure.

### 3.2 Graceful Asset Loading & Procedural Fallbacks
- The game must be playable from **Day 1** even before all 6 faction sprite sheets are painted.
- `AssetStore` loads PNG textures from `assets/` if present, and seamlessly falls back to crisp **stylized geometric ink-silhouette rendering** (helmets, shields, pikes, bows, banners in each faction's color palette) for any missing sprite or biome backdrop.
- This lets us build and playtest all 6 factions immediately while progressively plugging in bespoke artwork.

### 3.3 Sprite Sheet Slicing Convention
- Each faction sprite sheet (`assets/sprites/<faction>_units.png`) uses a consistent grid layout (or individual cropped textures via a small asset manifest) where each unit is anchored at **bottom-center feet** (`(0.5, 0.92)`), facing right by default (horizontally flipped for Right-side armies).
- Animation uses lightweight procedural transforms (walk bob, attack lunge tilt, hit-flash white overlay, knockback lean) combined with optional multi-frame sprites—delivering lively, responsive combat feel without needing 500 hand-drawn animation frames.

### 3.4 Data-Driven Balance & Save Safety
- `assets/data/factions.ron`, `campaign.ron`, and `upgrades.ron` are validated at startup (and in a unit test) to guarantee:
  - Every faction has exactly 6 units.
  - Every territory references valid neighbor IDs (bidirectional graph) and a valid faction/biome.
- Campaign saves write atomically (`save.json.tmp` → rename to `save.json`) so a crash never corrupts progress.

---

## 4. Development Phases & Milestones

| Phase | Milestone | Deliverable |
| :--- | :--- | :--- |
| **Phase 0** | Toolchain & Repo Bootstrap | Install Rust (`rustup`), `Cargo.toml`, empty `macroquad` window running at 60 FPS on macOS ARM64. |
| **Phase 1** | Data Layer & Pure Battle Sim | `factions.ron`, `upgrades.ron`, complete 8-lane `sim/` (movement, cooldowns, reach/stacking, armor, knockback, projectiles, Charge wave, win condition) + passing `cargo test` suite. |
| **Phase 2** | Playable Battlefield & Controls | Logical `1280×720` renderer, biome backdrop, 8-lane cursor, P1 keyboard controls (`WASD`+`Space`+`Q`+`Tab`), HUD (Territory Bar, Unit Cards, Charge Meter, Timer), procedural + sprite unit rendering. |
| **Phase 3** | Tactical AI & Local 2-Player | 3-difficulty AI (`Squire`, `Warlord`, `Tyrant`) + Local 2P Duel mode + Quick Skirmish setup screen. |
| **Phase 4** | Conquest Campaign & Upgrade Forge | 18-territory interactive parchment world map (`world_map.png`), War Camp upgrade & unit unlock shop, persistent JSON save/load, Victory/Defeat summary. |
| **Phase 5** | Visual Polish, VFX & Audio | Hit-flash, slash arcs, projectile trails, siege splash craters, screen shake, generated SFX (`.wav`), full sprite/biome asset integration. |
| **Phase 6** | Balance Pass & macOS Packaging | Automated AI-vs-AI balance tournament test, performance stress test (200 units @ 60 FPS), release build (`cargo build --release`). |

---

## 5. Verification Strategy

1. **Automated Headless Sim Tests (`cargo test`)**:
   - `test_data_integrity`: Validates all RON files (36 units, 18 territories, symmetric map graph).
   - `test_cooldown_and_deploy`: Verifies independent unit cooldowns and global cadence.
   - `test_charge_wave_spawns_across_lanes`: Verifies `Q` Charge spawns 8 standard units (or 4 heavy units) with speed/knockback buff and resets meter to `0`.
   - `test_pike_reach_stacking`: Verifies long-reach units behind a tank can damage enemies without taking front-line hits first.
   - `test_breach_and_victory`: Verifies crossing `x = FIELD_WIDTH` updates Territory Control Bar and triggers `BattleOutcome::LeftWin`.
   - `test_ai_vs_ai_headless_battle`: Runs a full 3-minute simulated battle between two AI factions in `<10 ms`, asserting no NaNs, no panics, and decisive completion.
   - `test_save_roundtrip`: Verifies `CampaignSave` serialization/deserialization.
2. **Interactive Playtest Checklist**:
   - Confirm `W/S`, `A/D`, `Space`, `Q`, `Tab` feel razor-sharp at 60 FPS.
   - Confirm Local 2-Player Duel handles simultaneous P1 + P2 key inputs cleanly.
   - Confirm Campaign flow: New Campaign → Battle → Earn Gold → Buy Upgrade / Unlock Unit → Conquer Adjacent Territory → Quit & Relaunch → Continue Campaign.
