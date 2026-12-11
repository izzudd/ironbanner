# IRONBANNER: Call to War — Game Design Specification (`SPEC.md`)

> A faithful, modern Rust reimagining of the classic Flash lane-strategy game ***Warlords: Call to Arms***, rendered in an **Illuminated Woodcut / Dark-Fantasy Storybook Ink** visual style and built to run natively on macOS (Apple Silicon) and desktop platforms.

---

## 1. Vision & Core Pillars

1. **100% Faithful *Warlords: Call to Arms* Gameplay Loop**:
   - **8 parallel horizontal lanes**, left-vs-right tug-of-war.
   - **Cooldown-based deployment** (no in-battle gold economy—pure rhythm, lane reading, and unit counterplay).
   - **Keyboard-first snap controls** (`W/S` lane, `A/D` unit, `Space` deploy, `Q` Charge!).
   - **The iconic `Q` Charge! wave** that floods the battlefield with momentum-buffed troops.
   - **Tactical reach, knockback, and pike-stacking** that reward formation timing over blind spam.
   - **Territory Conquest Campaign** across an illustrated continent with persistent gold upgrades and unit unlocks.
2. **Instant Visual Readability ("Illuminated Woodcut")**:
   - Bold black ink outlines, high-contrast silhouettes, and jewel-toned faction heraldry make all 36 unit types instantly distinguishable even when 80+ units clash across 8 narrow lanes.
3. **Deterministic, Headless-Testable Rust Core**:
   - Pure 60 Hz fixed-timestep simulation separated cleanly from rendering and audio, enabling deterministic AI tuning, replayability, and fast unit tests.

---

## 2. Game Modes

| Mode | Description |
| :--- | :--- |
| **Conquest Campaign** | Pick 1 of 6 factions and conquer all **18 territories** on *The Shattered Marches* world map. Earn gold from battles to unlock higher-tier units and purchase permanent army upgrades. Progress auto-saves to disk. |
| **Quick Skirmish** | Instant single battle: choose Player faction, AI faction, battlefield map (6 biomes), upgrade tier preset, and AI difficulty (**Squire**, **Warlord**, **Tyrant**). |
| **Local 2-Player Duel** | Classic same-keyboard head-to-head battle (P1 left vs. P2 right) with symmetrical cooldowns and Charge meters. |

---

## 3. Core Battlefield Mechanics

### 3.1 Battlefield Layout
- **Logical Viewport**: `1280 × 720` (integer/aspect-preserving scaling to any window size).
- **Playable Arena**: `x ∈ [60.0, 1220.0]` (`FIELD_WIDTH = 1160.0`), `y ∈ [140.0, 620.0]`.
- **8 Parallel Lanes** (`lane 0` at top to `lane 7` at bottom), each `60.0 px` tall.
- **Depth Sorting**: Entities render top-to-bottom by lane (`0..7`), then by `y_jitter`, so units in lower lanes naturally overlap upper lanes with crisp grounding shadows.
- **Spawn Anchors**:
  - **Left Side (Player 1)**: Spawns at `x = 60.0`, marches right (`+x`).
  - **Right Side (AI / Player 2)**: Spawns at `x = 1220.0`, marches left (`-x`).

### 3.2 Controls

| Action | Player 1 | Player 2 (Local Duel) | Mouse / Alt |
| :--- | :--- | :--- | :--- |
| Select Lane Up / Down | `W` / `S` | `↑` / `↓` | Hover / Scroll |
| Cycle Unit Left / Right | `A` / `D` | `←` / `→` | Number keys `1`–`6` |
| Deploy Selected Unit | `Space` | `Enter` / `Right Shift` | Left Click |
| Unleash **CHARGE!** | `Q` | `/` / `Right Ctrl` | Right Click / HUD Button |
| Toggle Auto-Deploy | `Tab` | `\` | HUD Toggle |
| Pause / Menu | `Esc` / `P` | `Esc` / `P` | HUD Button |

### 3.3 Cooldown-Based Deployment
- Each of the 6 unit slots has its own **independent recruitment cooldown** (`cooldown_sec`), ranging from `1.6s` (Tier 1 skirmishers) to `13.0s` (Tier 5 Behemoths/Siege).
- A short **global deploy cadence** (`0.20s`) prevents accidental double-spawns while keeping fast multi-lane deployment snappy.
- **Auto-Deploy (`Tab`)**: Optional toggle (faithful to *Warlords*) that automatically deploys the currently highlighted unit into the selected lane the instant its cooldown reaches `0`.

### 3.4 The Charge Mechanic (`Q`)
- **Charge Meter**: `0.0` to `100.0`.
  - Passive gain: `+2.2 / sec`.
  - Combat gain: `+1.8` per enemy killed by your troops; `+0.6` when your troops suffer a casualty (rubber-band comeback energy).
  - Modified by the **Warhorn Fury** upgrade (`+18%` per level).
- **Activation (`Q` at 100%)**:
  - Resets Charge Meter to `0`, triggers a warhorn audio cue + banner flash.
  - Spawns a **Charge Wave** of the currently selected unlocked unit:
    - **Standard Units (Tiers 1–4)**: Spawns **1 unit in every lane (`0..7`)** simultaneously (8 units total).
    - **Colossal / Siege Units (Tier 5/6)**: Spawns **4 units across staggered lanes** (`0, 2, 4, 6` or `1, 3, 5, 7`) so Behemoths feel devastating without breaking lane balance.
  - **Charge Buff**: All units spawned by the Charge Wave receive `+35% movement speed` and `+40% knockback force` for `5.0 seconds`, marked by a glowing golden ink trail.

### 3.5 Combat Simulation (60 Hz Fixed Timestep)
Every unit in a lane operates as a clean state machine: `Marching` → `Windup` → `Recovering` → `Dying`.

- **Target Acquisition**:
  - Units scan the **same lane** ahead of them for the closest living enemy within `weapon_range`.
  - **Long Reach & Pike-Stacking**: Friendly units do **not** hard-collide with each other, allowing long-reach units (`Halberdier`, `Pikemaster`) to stand slightly behind shielded infantry or stack tightly when pushed back, poking enemies simultaneously.
  - **Soft Separation**: Friendly units of the same archetype apply a tiny visual `y_jitter` (`±4 px`) so stacked units remain readable.
- **Damage Formula**:
  ```text
  armor_mitigation = clamp(target.armor * 0.08, 0.0, 0.65)
  if attacker.armor_piercing {
      armor_mitigation *= 0.4
  }
  effective_damage = max(1.0, attacker.attack * (1.0 - armor_mitigation))
  ```
- **Knockback & Momentum**:
  - Melee hits and heavy projectiles push the target backward along `x` by `attacker.knockback * (1.0 - target.knockback_resist)`.
  - Knockback interrupts neither windup nor marching permanently, but physically shoves enemy formations back—enabling cavalry charges and troll swings to crack defensive lines.
- **Projectiles**:
  - Ranged units (`Archer`, `Javelin`, `Mage`, `Trebuchet`, `Catapult`, `Mortar`) spawn ballistic projectiles moving toward the target's lane position.
  - **Siege Splash**: Tier-6 Siege projectiles deal `100%` damage to their primary lane impact zone (`radius 36 px`) and `50%` splash damage to adjacent lanes (`lane ± 1`).
- **Gold Earned in Battle**:
  - Every enemy killed awards `enemy.bounty_gold` directly to the battle tally (displayed in the HUD and banked at the end of the match).

### 3.6 Win Condition & Territory Control Bar
- **Territory Control Bar**: Float value `control ∈ [-100.0, +100.0]`, starting at `0.0` (50/50 split).
  - Left side (P1) wins immediately at `control >= +100.0`.
  - Right side (AI/P2) wins immediately at `control <= -100.0`.
- **Breaching**:
  - When a Left unit crosses `x >= 1220.0`, it is removed from the arena and adds `+unit.breach_weight` to `control` (with a dramatic horn sting and bar shake).
  - When a Right unit crosses `x <= 60.0`, it subtracts `-unit.breach_weight` from `control`.
- **Battle Timer**: `180 seconds` (`3:00`). If time expires before either side reaches `±100`, whoever holds the advantage (`control > 0` for Left, `control < 0` for Right; tie goes to defender) wins the battle.

---

## 4. Playable Factions & Unit Roster (6 Factions × 6 Units = 36 Units)

Each faction has **6 unit tiers** covering distinct tactical roles:
- **Slot 1 (Unlocked at start)**: Core Infantry / Skirmisher (fast cooldown)
- **Slot 2 (Unlocked at start)**: Ranged Support
- **Slot 3 (Unlockable)**: Reach / Anti-Cavalry / Specialist
- **Slot 4 (Unlockable)**: Shock / Cavalry / Heavy Bruiser
- **Slot 5 (Unlockable)**: Elite Champion / Behemoth
- **Slot 6 (Unlockable)**: Siege Engine / Artillery

### 4.1 The Iron Crown (Human Kingdom) — *Cobalt & Burnished Steel*
*Identity*: Disciplined formations, high armor, supreme pike-and-shield staying power.

| Slot | Unit | Role | HP | Armor | Atk | Reach | Speed | CD (s) | Breach | Unlock Gold |
| :--- | :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| 1 | **Militia Footman** | Melee Infantry | 85 | 2 | 14 | 26 | 62 | 1.8 | 7 | Free |
| 2 | **Longbowman** | Ranged Archer | 50 | 1 | 12 | 340 | 56 | 3.2 | 6 | Free |
| 3 | **Halberdier** | Long Reach (AP) | 95 | 2 | 22 | 68 | 54 | 3.6 | 9 | 350 |
| 4 | **Knight-Errant** | Fast Cavalry | 150 | 4 | 32 | 38 | 112 | 6.0 | 14 | 750 |
| 5 | **Royal Vanguard** | Heavy Tank | 260 | 6 | 42 | 36 | 46 | 8.5 | 18 | 1400 |
| 6 | **Siege Trebuchet** | Splash Artillery | 180 | 3 | 65 | 620 | 24 | 13.0 | 22 | 2200 |

### 4.2 Verdant Wardens (Sylvan Elves) — *Emerald & Autumn Gold*
*Identity*: Blistering speed, superior ranged volleys, agile melee; low armor.

| Slot | Unit | Role | HP | Armor | Atk | Reach | Speed | CD (s) | Breach | Unlock Gold |
| :--- | :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| 1 | **Briar Runner** | Fast Skirmisher | 68 | 1 | 15 | 26 | 82 | 1.6 | 7 | Free |
| 2 | **Gale Archer** | Rapid Ranged | 48 | 1 | 15 | 390 | 68 | 2.8 | 6 | Free |
| 3 | **Twin-Blade Dancer** | Rapid Melee | 88 | 2 | 26 | 34 | 86 | 3.4 | 10 | 350 |
| 4 | **Stag Rider** | Swift Cavalry | 130 | 3 | 34 | 42 | 130 | 5.6 | 15 | 750 |
| 5 | **Thornback Treant** | Living Behemoth | 340 | 5 | 48 | 48 | 38 | 9.5 | 20 | 1400 |
| 6 | **Root-Slinger Ballista** | Piercing Bolt | 150 | 2 | 58 | 660 | 28 | 12.0 | 20 | 2200 |

### 4.3 Frostfang Clans (Northern Orcs) — *Crimson & Ash Iron*
*Identity*: Relentless aggression, heavy melee damage, high knockback, short range.

| Slot | Unit | Role | HP | Armor | Atk | Reach | Speed | CD (s) | Breach | Unlock Gold |
| :--- | :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| 1 | **Raider Axeman** | Heavy Brawler | 95 | 2 | 19 | 28 | 64 | 2.0 | 8 | Free |
| 2 | **Javelin Hurler** | Mid-Range AP | 65 | 1 | 18 | 240 | 62 | 3.0 | 7 | Free |
| 3 | **Skull-Cleaver** | Knockback Melee | 135 | 3 | 30 | 38 | 58 | 4.2 | 11 | 350 |
| 4 | **Warg Rider** | Shock Cavalry | 145 | 2 | 36 | 34 | 124 | 5.4 | 14 | 750 |
| 5 | **War-Chieftain** | Cleaving Champion | 290 | 5 | 56 | 44 | 56 | 9.0 | 20 | 1400 |
| 6 | **Ember Catapult** | Splash Artillery | 175 | 3 | 68 | 560 | 26 | 12.5 | 22 | 2200 |

### 4.4 Cragborn Host (Mountain Trolls) — *Ochre & Granite*
*Identity*: Massive health pools and crushing knockback; slow movement and longer cooldowns.

| Slot | Unit | Role | HP | Armor | Atk | Reach | Speed | CD (s) | Breach | Unlock Gold |
| :--- | :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| 1 | **Stone-Slinger** | Light Ranged | 75 | 2 | 13 | 250 | 54 | 2.1 | 7 | Free |
| 2 | **Maul-Bearer** | Tough Infantry | 130 | 3 | 22 | 34 | 50 | 2.9 | 9 | Free |
| 3 | **Ironhide Crusher** | Armored Wall | 190 | 5 | 28 | 38 | 44 | 4.8 | 12 | 350 |
| 4 | **Boulder Lobber** | Heavy Ranged | 160 | 3 | 38 | 360 | 40 | 6.5 | 13 | 750 |
| 5 | **Elder Mountain Troll** | Colossal Monster | 440 | 6 | 72 | 56 | 36 | 11.5 | 26 | 1500 |
| 6 | **Ironwood Ram** | Armored Breacher | 380 | 7 | 45 | 32 | 48 | 12.5 | 30 | 2200 |

### 4.5 Ashen Covenant (Undead Legion) — *Bone White & Spectral Teal*
*Identity*: Endless fast-spawning waves, rapid scythe whirlers, attrition warfare.

| Slot | Unit | Role | HP | Armor | Atk | Reach | Speed | CD (s) | Breach | Unlock Gold |
| :--- | :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| 1 | **Risen Thrall** | Cheap Swarm | 62 | 1 | 12 | 24 | 66 | 1.3 | 6 | Free |
| 2 | **Bone Archer** | Ranged Volley | 45 | 1 | 13 | 330 | 58 | 2.7 | 6 | Free |
| 3 | **Scythe Whirler** | Fast AoE Melee | 100 | 2 | 28 | 46 | 74 | 3.6 | 10 | 350 |
| 4 | **Dread Knight** | Heavy Cavalry | 165 | 4 | 34 | 40 | 108 | 6.0 | 15 | 750 |
| 5 | **Flesh Abomination** | High-HP Hulk | 350 | 4 | 52 | 46 | 42 | 9.5 | 22 | 1400 |
| 6 | **Skull Mortar** | Cursed Splash | 165 | 2 | 64 | 600 | 26 | 12.0 | 22 | 2200 |

### 4.6 Cinderborn Pact (Abyssal Demons) — *Obsidian & Molten Orange*
*Identity*: High-impact elites, armor-piercing fire magic, devastating late-game power.

| Slot | Unit | Role | HP | Armor | Atk | Reach | Speed | CD (s) | Breach | Unlock Gold |
| :--- | :--- | :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| 1 | **Imp Skirmisher** | Agile Swarm | 58 | 1 | 15 | 24 | 86 | 1.5 | 6 | Free |
| 2 | **Hellfire Acolyte** | Armor-Piercing Mage | 55 | 1 | 22 | 350 | 56 | 3.8 | 8 | Free |
| 3 | **Obsidian Pikemaster** | Long Reach (AP) | 115 | 3 | 28 | 74 | 58 | 4.4 | 11 | 400 |
| 4 | **Magma Flailer** | Heavy Knockback | 175 | 4 | 40 | 48 | 62 | 6.2 | 15 | 850 |
| 5 | **Abyssal Dreadlord** | Demon Boss | 380 | 6 | 68 | 54 | 52 | 11.0 | 25 | 1600 |
| 6 | **Brimstone Cannon** | Hellfire Siege | 190 | 4 | 76 | 640 | 24 | 13.5 | 24 | 2400 |

---

## 5. Campaign Map & Progression

### 5.1 The Shattered Marches (18 Territories, 6 Biomes)
The continent is a connected graph of **18 territories** (3 per faction):
- **Crownlands** (*Sunlit Causeway*): `Oakhaven Crossing`, `King's Road`, `Ironhold Citadel`
- **Whisperwood** (*Whispering Canopy*): `Mossy Glen`, `Silverleaf Glade`, `Elder Bough`
- **Frostfang Peaks** (*Frostbite Gorge*): `Redhorn Pass`, `Timberwolf Ridge`, `Frostfang Stronghold`
- **Cragspire** (*Basalt Bridge*): `Granite Ford`, `Thunderstep`, `Cragborn Bastion`
- **Marrowfen** (*Marrowfen Marsh*): `Weeping Mire`, `Sunken Crypt`, `Necropolis Gate`
- **The Caldera** (*Obsidian Gate*): `Ashfall Wastes`, `Brimstone Rift`, `Cinder Throne`

- **Adjacency**: Players can attack any enemy territory connected by a road to a territory they already control.
- **Territory Difficulty**: Borderland territories (`Tier 1–2` enemy units, Upgrade Lv 0), Heartlands (`Tier 1–4`, Upgrade Lv 2), Citadels (`Tier 1–6`, Upgrade Lv 4; campaign AI capped at Lv 4).
- **Victory**: Capturing all 18 territories completes the campaign with a Victory Chronicle screen (total battles, gold earned, units slain, elapsed time).

### 5.2 War Camp Upgrades (Between Battles)
Every upgrade has **10 levels** (costs: `250`, `500`, `900`, `1400`, `2100`, `3000`, `4100`, `5400`, `6900`, `8600` Gold):
1. **Weapon Mastery**: `+12%` attack damage per level (all units).
2. **Ironclad Armor**: `+15%` max HP and `+0.5` armor rating per level.
3. **Forced March**: `+8%` movement speed per level.
4. **Drill & Muster**: `-9%` recruitment cooldown per level.
5. **Warhorn Fury**: `+18%` Charge Meter generation per level.

---

## 6. AI Opponent Design

The AI plays by the **exact same rules** as the player (same unit cooldowns, same Charge Meter—no hidden unit spawning). It uses a clean tactical evaluator running every `0.35s`:
1. **Threat Assessment per Lane (`0..7`)**:
   - Computes danger score per lane based on how close enemy units are to the AI's edge (`x = 1220`), weighted by their HP and breach weight.
2. **Counter Selection**:
   - Picks from its currently off-cooldown unlocked units:
     - Against enemy cavalry/fast melee → prefers Reach/Spearmen.
     - Against enemy ranged stacks → prefers Fast Cavalry or Heavy Shields.
     - On open/winning lanes → pushes with high-breach infantry or Siege.
3. **Difficulty Scaling**:
   - **Squire**: `0.85s` reaction interval, occasional suboptimal lane choice, uses Charge on Tier 1–2 units.
   - **Warlord**: `0.40s` reaction interval, defends threatened lanes reliably, saves Charge for Tier 3–4 units.
   - **Tyrant**: `0.20s` reaction interval, actively stacks pikemen + ranged support, coordinates Siege behind tanks, and times `Q` Charge waves with Tier 4–5 power units to shatter pushes.

---

## 7. Art, UI & Audio Direction

### 7.1 Visual Style ("Illuminated Woodcut")
- **Color Palette**:
  - Parchment UI: `#F2E6CE` (vellum), `#2B2118` (sepia ink), `#C99A3B` (burnished gold), `#7A241E` (wax seal crimson).
  - High-saturation faction accents so left vs. right armies never visually blend together (plus subtle team-colored ground rings beneath units).
- **Juice & Feedback**:
  - White hit-flash (`0.08s`) on damage.
  - Attack lunge tilt & weapon arc slash VFX.
  - Dust puffs on marching/cavalry hooves, floating damage/bounty popups (subtle, toggleable).
  - Screen shake on Siege impact, `Q` Charge warhorn, and Camp Breach.
  - Graceful death fade + fallen weapon/shield silhouette that vanishes after `2.0s`.

### 7.2 Audio Direction
- Procedural/layered retro-fantasy SFX:
  - Steel clangs, bowstring twangs, heavy thuds, warhorn blast (Charge!), horn sting (Camp Breach), coin clink (Upgrade), parchment rustle (Map click).
- Atmospheric looping battle percussion / medieval drums (toggleable Mute `M`).

---

## 8. Non-Functional Requirements & Verification Targets
- **Target Platform**: macOS Apple Silicon (`aarch64-apple-darwin`) primary; portable to x86_64 macOS, Linux, and Windows.
- **Performance**: Locked `60 FPS` with `150+` simultaneous units + projectiles on screen.
- **Reliability**: Deterministic headless battle tests (`cargo test`) validating cooldowns, Charge waves, knockback, reach stacking, breach win conditions, AI behavior, and save/load serialization.
- **Save File Location**: `~/Library/Application Support/ironbanner/save.json` on macOS (via standard env/home path resolution).
