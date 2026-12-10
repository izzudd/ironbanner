# IRONBANNER: Call to War — Execution Checklist (`TASKS.md`)

> Track implementation progress step-by-step. Each task maps directly to `SPEC.md` and `PLAN.md`.

---

## Phase 0: Environment & Project Bootstrap
- [x] **0.1** Install Rust toolchain via `rustup` (`rustc`, `cargo`) and verify `rustc --version` on Apple Silicon macOS.
- [x] **0.2** Initialize `Cargo.toml` with `macroquad = { version = "0.4.16", features = ["audio"] }`, `serde`, `serde_json`, `ron`, `rand`.
- [x] **0.3** Create skeleton `src/main.rs` opening a `1280×720` window titled `"IRONBANNER: Call to War"` and verify `cargo run` launches cleanly at 60 FPS.

## Phase 1: Data Definitions & Pure Simulation (`src/data/`, `src/sim/`)
- [x] **1.1** Define data structs in `src/data/` (`FactionDef`, `UnitDef`, `UpgradeDef`, `TerritoryDef`) with `serde::Deserialize`.
- [x] **1.2** Author `assets/data/factions.ron` with all **6 factions × 6 units (36 units)** matching `SPEC.md`.
- [x] **1.3** Author `assets/data/upgrades.ron` (5 global upgrades × 5 levels) and `assets/data/campaign.ron` (18 territories + adjacency graph).
- [x] **1.4** Implement `src/sim/unit.rs` and `src/sim/deployment.rs`: 8 lanes, independent unit cooldowns, global deploy cadence, and `Q` Charge Wave spawning + buff timers.
- [x] **1.5** Implement `src/sim/combat.rs`: same-lane target acquisition, weapon reach & pike-stacking, armor mitigation + armor-piercing formula, knockback physics.
- [x] **1.6** Implement `src/sim/projectile.rs`: ballistic arrows/bolts/fireballs and Tier-6 Siege splash damage (`lane ± 1`).
- [x] **1.7** Implement `src/sim/mod.rs` & `src/sim/events.rs`: `BattleState::step(dt)`, Territory Control Bar (`-100..+100`), camp breaching, 180s battle timer, gold bounty tracking, and `SimEvent` queue.
- [x] **1.8** Write headless `cargo test` suite covering RON validation, cooldowns, Charge waves, pike-stacking, breaching, and deterministic RNG.

## Phase 2: Battlefield Renderer, Controls & HUD (`src/render/`)
- [x] **2.1** Build logical `1280×720` camera with aspect-ratio letterboxing and mouse coordinate projection (`src/render/mod.rs`).
- [x] **2.2** Build `AssetStore` (`src/render/assets.rs`) loading `assets/` PNG textures with graceful stylized ink-silhouette fallbacks.
- [x] **2.3** Render 8-lane battlefield (`src/render/battlefield.rs`): biome backdrop, subtle lane guides, deployment banner cursor, depth-sorted units with walk bob / attack lunge / HP pips, and projectiles.
- [x] **2.4** Implement P1 input handler (`W/S` lane, `A/D` unit, `Space` deploy, `Q` Charge, `Tab` auto-deploy, `1–6` quick-select, `Esc` pause).
- [x] **2.5** Build parchment-styled Battle HUD (`src/render/hud.rs`): Territory Control Bar, Battle Timer, Charge Meter (`Q` glow at 100%), Gold Counter, and 6 Unit Cards with cooldown sweeps.

## Phase 3: Tactical AI & Skirmish / 2P Duel Modes
- [x] **3.1** Implement `src/sim/ai.rs`: per-lane threat scoring, unit counter selection, Charge timing, and 3 difficulty profiles (`Squire`, `Warlord`, `Tyrant`).
- [x] **3.2** Add headless AI-vs-AI battle simulation test (`cargo test test_ai_vs_ai`).
- [x] **3.3** Implement Player 2 input mapping (`Arrows` + `Enter` + `/`) for **Local 2-Player Duel** mode.
- [x] **3.4** Build **Main Menu** (using `assets/ui/title_banner.png`) and **Quick Skirmish** setup screen (faction, opponent, biome, difficulty selector).

## Phase 4: Conquest Campaign & Upgrade Forge
- [x] **4.1** Implement `src/data/save.rs`: atomic JSON campaign save/load (`~/Library/Application Support/ironbanner/save.json`).
- [x] **4.2** Build **Faction Select** screen for starting a new Conquest Campaign (displaying faction banner, playstyle summary, and roster preview).
- [x] **4.3** Build interactive **World Map** screen (`assets/maps/world_map.png`) rendering all 18 territories, faction ownership banners, road connections, attackable highlights, and enemy garrison previews.
- [x] **4.4** Build **War Camp / Upgrade Forge** screen: spend Gold to unlock Tiers 3–6 units and level up the 5 global upgrades (Lv 1–5) with clear stat previews.
- [x] **4.5** Build **Post-Battle Summary** (Victory / Defeat, Gold breakdown, casualties) and **Campaign Victory Chronicle** screen.

## Phase 5: Juice, VFX, Audio & Remaining Art Assets
- [x] **5.1** Implement `src/render/vfx.rs` consuming `SimEvent`: white hit-flash, melee slash arcs, arrow trails, siege impact dust/craters, Charge golden aura, floating gold bounties, and subtle screen shake.
- [x] **5.2** Generate/add WAV sound effects in `assets/audio/` (sword clash, bow twang, heavy thud, warhorn Charge, breach horn, coin clink, UI click) and wire `src/audio/mod.rs` with `M` mute toggle.
- [x] **5.3** Complete remaining faction sprite sheets (Verdant Wardens, Cragborn Host, Ashen Covenant, Cinderborn Pact) and remaining 4 biome backdrops.

## Phase 6: Balance, Stress Test & Release Build
- [x] **6.1** Run automated AI-vs-AI faction matrix test (`6 × 6` matchups) and tune `assets/data/factions.ron` so no faction has an unintended >65% win rate on equal upgrades.
- [x] **6.2** Verify 60 FPS performance under heavy load (200+ simultaneous units & projectiles) on Apple Silicon macOS.
- [x] **6.3** Build optimized release binary (`cargo build --release`) and do a full end-to-end playtest of Campaign, Skirmish, and 2-Player Duel.
