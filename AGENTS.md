# IRONBANNER: Call to War (`warlords.rs`)

Build **IRONBANNER: Call to War** — a faithful, native-macOS Rust reimagining of the classic Flash lane-strategy game ***Warlords: Call to Arms*** in an **Illuminated Woodcut / Dark-Fantasy Storybook Ink** visual style.

## What You Are Building
- **Core Loop**: 8-lane horizontal tug-of-war battlefield (`1280×720` logical viewport), keyboard-first snap controls (`W/S` lane, `A/D` unit, `Space` deploy, `Q` **Charge!** wave, `Tab` auto-deploy), independent per-unit recruitment cooldowns, tactical weapon reach/pike-stacking & knockback, Territory Control Bar win condition.
- **Content**: 6 playable factions × 6 units (36 units), 6 battlefield biomes, 18-territory Conquest Campaign (*The Shattered Marches*) with persistent JSON saves and 5 War Camp upgrades, Quick Skirmish (3 AI tiers), and Local 2-Player Duel.
- **Stack**: Rust + `macroquad 0.4.16` (`audio` feature), `ron` + `serde` for data-driven balance, `serde_json` for saves, `rand` (`small_rng`) for deterministic simulation.

## Non-Negotiable Invariants
- **Pure simulation boundary**: Keep `src/sim/` completely free of `macroquad` imports. All battle logic ticks via fixed `1/60s` steps and emits `SimEvent` values consumed by rendering and audio.
- **Data-driven content**: Define factions, units, territories, and upgrades in `assets/data/*.ron`, validated by unit tests.
- **Graceful asset fallbacks**: Render stylized ink-silhouette fallbacks for any sprite or backdrop not yet present in `assets/`, so all 6 factions remain playable at every milestone.
- **Checkable verification**: Every completed task leaves `cargo test` green and `cargo build` warning-free on Apple Silicon macOS (`aarch64-apple-darwin`).

## Project Documents (Read On Demand)
- **[BUILD.md](BUILD.md)** — **Mandatory before writing or delegating code.** Multi-agent build hierarchy (`qwen4-max` Orchestrator → `hermes` Builder → `ds4.1 flash` Workers), delegation protocol, parallel fan-out map, and integration gates.
- **[SPEC.md](SPEC.md)** — Read when implementing or tuning gameplay mechanics, controls, unit stats, AI behavior, campaign map, or visual/audio rules.
- **[PLAN.md](PLAN.md)** — Read when scaffolding modules, designing interfaces between `data/`, `sim/`, `render/`, and `audio/`, or wiring tests.
- **[TASKS.md](TASKS.md)** — Read when selecting the next phase/task to execute and update checkboxes as milestones pass verification.
