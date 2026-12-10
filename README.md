# IRONBANNER: Call to War

A native Rust + `macroquad` lane-strategy reimagining of the classic Flash game ***Warlords: Call to Arms*** in an Illuminated Woodcut / Dark-Fantasy Storybook Ink style.

## Features
- **8-Lane Tug-of-War Combat**: Snap-control deployment, independent per-unit recruitment cooldowns, weapon reach / pike-stacking, knockback, siege splash, and Territory Control Bar victory.
- **6 Playable Factions × 6 Units (36 Animated Units)**:
  - **The Iron Crown** (*Shield Wall*: bonus armor & knockback resist near lane allies)
  - **Verdant Wardens** (*Ambush Volley*: bonus first-strike damage & range)
  - **Frostfang Clans** (*Bloodlust*: stacking speed & attack bonus on kills)
  - **Cragborn Host** (*Seismic Stomp*: heavy knockback & splash impact)
  - **Ashen Covenant** (*Necrotic Tide*: slain units fuel bonus charge & spawn thralls)
  - **Cinderborn Pact** (*Hellfire Detonation*: burning DoT & fiery death bursts)
- **Game Modes**:
  - **Conquest Campaign (*The Shattered Marches*)**: 18 territories across 6 biomes, 5 War Camp upgrades, and persistent JSON saves.
  - **Quick Skirmish**: Choose any faction, biome, and AI tier (*Squire*, *Warlord*, *Tyrant*).
  - **Local 2-Player Duel**: Shared-keyboard head-to-head.
  - **Settings**: Audio toggle & master volume, Screen Shake (*Full / Battlefield Only / Off*), Gold Bounty Popups, and Charge Lane Alert.

## Controls
- **Player 1 (Campaign / Skirmish)**:
  - `W` / `S` or `Up` / `Down`: Select lane
  - `A` / `D` or `Left` / `Right`: Select unit
  - `Space` or `Enter`: Deploy unit
  - `Q`: Unleash **Charge!** wave (when full)
  - `Tab`: Toggle auto-deploy
  - `M`: Mute/unmute audio
  - `Esc`: Pause
- **Local 2-Player Duel**:
  - **P1**: `W/S`, `A/D`, `Space`, `Q`, `Tab`
  - **P2**: `Up/Down`, `Left/Right`, `Enter` / `Right Shift`, `/` / `Right Ctrl`

## Play in Browser
Play live on GitHub Pages: **https://izzudd.github.io/ironbanner/**

## Quick Start (Native)
```sh
cargo run --release
```

Build for WebAssembly:
```sh
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown
```

Run the test suite:
```sh
cargo test --all-targets
```
