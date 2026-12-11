//! PURE simulation — no macroquad imports anywhere under `src/sim/`.
//! Fixed 1/60s steps; all feedback leaves via `SimEvent`.

pub mod ai;
pub mod combat;
pub mod deployment;
pub mod events;
pub mod projectile;
pub mod unit;

use crate::data::{FactionDef, UpgradeDef};
use rand::rngs::SmallRng;
use rand::SeedableRng;
use std::collections::BTreeMap;

pub use ai::{AiController, AiDifficulty};
pub use events::{SimEvent, TraitPulseKind};
pub use projectile::Projectile;
pub use unit::{UnitAnimState, UnitEntity};

// ── Logical geometry (SPEC §3.1) ────────────────────────────────────────────
pub const VIEW_W: f32 = 1280.0;
pub const VIEW_H: f32 = 720.0;
pub const FIELD_X_MIN: f32 = 60.0;
pub const FIELD_X_MAX: f32 = 1220.0;
pub const FIELD_WIDTH: f32 = FIELD_X_MAX - FIELD_X_MIN;
pub const FIELD_Y_MIN: f32 = 272.0;
pub const FIELD_Y_MAX: f32 = 624.0;
pub const LANES: usize = 8;
pub const LANE_H: f32 = 44.0;
pub const DT: f32 = 1.0 / 60.0;
pub const BATTLE_TIME: f32 = 180.0;

// ── Deployment & Charge tuning (SPEC §3.3–3.4) ─────────────────────────────
pub const GLOBAL_CADENCE: f32 = 0.20;
pub const CHARGE_MAX: f32 = 100.0;
pub const CHARGE_PASSIVE_PER_SEC: f32 = 2.2;
pub const CHARGE_PER_KILL: f32 = 1.8;
pub const CHARGE_PER_LOSS: f32 = 0.6;
pub const CHARGE_SPEED_MULT: f32 = 1.35;
pub const CHARGE_KNOCKBACK_MULT: f32 = 1.40;
pub const CHARGE_BUFF_SEC: f32 = 5.0;

/// Vertical center of a lane in logical space.
pub fn lane_y(lane: u8) -> f32 {
    FIELD_Y_MIN + lane as f32 * LANE_H + LANE_H * 0.5
}

/// Which army a unit/command belongs to. Left spawns at FIELD_X_MIN marching
/// right; Right spawns at FIELD_X_MAX marching left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub fn dir(self) -> f32 {
        match self {
            Side::Left => 1.0,
            Side::Right => -1.0,
        }
    }
    pub fn spawn_x(self) -> f32 {
        match self {
            Side::Left => FIELD_X_MIN,
            Side::Right => FIELD_X_MAX,
        }
    }
    pub fn other(self) -> Side {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }
}

/// Keyboard-first player intents (SPEC §3.2). Both human players and the AI
/// emit these; the sim never reads hardware directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerCommand {
    LaneUp,
    LaneDown,
    UnitPrev,
    UnitNext,
    SelectUnit(usize),
    SelectLane(u8),
    Deploy,
    Charge,
    ToggleAuto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BattleOutcome {
    Ongoing,
    LeftWin,
    RightWin,
}

/// Per-army bookkeeping: roster, cooldowns, Charge meter, selection, gold.
#[derive(Debug, Clone)]
pub struct SideState {
    pub side: Side,
    pub faction: FactionDef,
    /// Which slots (0-based indices into faction.units) may be deployed.
    pub unlocked: [bool; 6],
    /// Remaining recruitment cooldown per slot, seconds.
    pub cooldowns: [f32; 6],
    pub charge: f32,
    pub gold: u32,
    pub selected_unit: usize,
    pub selected_lane: u8,
    pub auto_deploy: bool,
    pub global_cadence: f32,
    /// Accumulated upgrade effect values (keys: attack_mult, hp_mult,
    /// armor_add, speed_mult, cooldown_mult, charge_gain_mult).
    pub upgrade_effects: BTreeMap<String, f32>,
    /// Kills / losses this battle, for post-battle summaries.
    pub kills: u32,
    pub losses: u32,
    /// Cumulative kills counter for trait triggers (e.g. Necrotic Tide every 3rd kill).
    pub trait_kill_counter: u32,
}

impl SideState {
    pub fn new(side: Side, faction: FactionDef, unlocked: [bool; 6], upgrade_effects: BTreeMap<String, f32>) -> Self {
        Self {
            side,
            faction,
            unlocked,
            cooldowns: [0.0; 6],
            charge: 0.0,
            gold: 0,
            selected_unit: 0,
            selected_lane: 3,
            auto_deploy: false,
            global_cadence: 0.0,
            upgrade_effects,
            kills: 0,
            losses: 0,
            trait_kill_counter: 0,
        }
    }

    pub fn effect(&self, key: &str, default: f32) -> f32 {
        *self.upgrade_effects.get(key).unwrap_or(&default)
    }

    /// Effective recruitment cooldown for a slot after Drill & Muster.
    pub fn effective_cooldown(&self, slot: usize) -> f32 {
        self.faction.units[slot].cooldown_sec * self.effect("cooldown_mult", 1.0)
    }
}

/// Everything needed to start a deterministic battle.
#[derive(Debug, Clone)]
pub struct BattleConfig {
    pub left_faction: FactionDef,
    pub right_faction: FactionDef,
    pub left_unlocked: [bool; 6],
    pub right_unlocked: [bool; 6],
    /// upgrade id -> level (0..=10), per side.
    pub left_upgrades: BTreeMap<String, u8>,
    pub right_upgrades: BTreeMap<String, u8>,
    pub upgrades: Vec<UpgradeDef>,
    pub seed: u64,
}

/// The whole battlefield. Tick with `step(DT, &p1_cmds, &p2_cmds)`.
pub struct BattleState {
    pub units: Vec<UnitEntity>,
    pub projectiles: Vec<Projectile>,
    pub left: SideState,
    pub right: SideState,
    /// Territory Control Bar, -100 (Right wins) .. +100 (Left wins).
    pub control: f32,
    pub time_left: f32,
    pub outcome: BattleOutcome,
    pub rng: SmallRng,
    pub next_id: u32,
    /// SimEvents produced by the current step (drained by callers).
    pub events: Vec<SimEvent>,
}

impl BattleState {
    pub fn new(config: BattleConfig) -> Self {
        let left_effects = unit::accumulate_effects(&config.upgrades, &config.left_upgrades);
        let right_effects = unit::accumulate_effects(&config.upgrades, &config.right_upgrades);
        Self {
            units: Vec::new(),
            projectiles: Vec::new(),
            left: SideState::new(Side::Left, config.left_faction, config.left_unlocked, left_effects),
            right: SideState::new(Side::Right, config.right_faction, config.right_unlocked, right_effects),
            control: 0.0,
            time_left: BATTLE_TIME,
            outcome: BattleOutcome::Ongoing,
            rng: SmallRng::seed_from_u64(config.seed),
            next_id: 1,
            events: Vec::new(),
        }
    }

    pub fn side(&self, side: Side) -> &SideState {
        match side {
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }

    pub fn side_mut(&mut self, side: Side) -> &mut SideState {
        match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        }
    }

    pub fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Advance one fixed timestep. `dt` must equal `DT` (1/60s).
    /// Returns the events emitted this step (also stored in `self.events`).
    pub fn step(&mut self, dt: f32, p1_cmds: &[PlayerCommand], p2_cmds: &[PlayerCommand]) -> Vec<SimEvent> {
        self.events.clear();
        if self.outcome != BattleOutcome::Ongoing {
            return std::mem::take(&mut self.events);
        }

        deployment::handle_commands(self, Side::Left, p1_cmds);
        deployment::handle_commands(self, Side::Right, p2_cmds);
        deployment::tick_cooldowns(&mut self.left, dt);
        deployment::tick_cooldowns(&mut self.right, dt);
        let left_gain = CHARGE_PASSIVE_PER_SEC * dt * self.left.effect("charge_gain_mult", 1.0);
        let right_gain = CHARGE_PASSIVE_PER_SEC * dt * self.right.effect("charge_gain_mult", 1.0);
        deployment::add_charge(&mut self.left, left_gain);
        deployment::add_charge(&mut self.right, right_gain);

        deployment::tick_auto_deploy(self, Side::Left);
        deployment::tick_auto_deploy(self, Side::Right);
        combat::step_combat(self, dt);
        projectile::step_projectiles(self, dt);
        self.handle_breaches();

        self.time_left -= dt;
        if self.outcome == BattleOutcome::Ongoing {
            if self.control >= 100.0 {
                self.finish(BattleOutcome::LeftWin);
            } else if self.control <= -100.0 {
                self.finish(BattleOutcome::RightWin);
            } else if self.time_left <= 0.0 {
                self.time_left = 0.0;
                // Tie goes to the defender (Right).
                self.finish(if self.control > 0.0 { BattleOutcome::LeftWin } else { BattleOutcome::RightWin });
            }
        }
        std::mem::take(&mut self.events)
    }

    fn finish(&mut self, outcome: BattleOutcome) {
        self.outcome = outcome;
        self.events.push(SimEvent::BattleEnded { outcome });
    }

    /// Units crossing the enemy camp edge breach: removed, control shifted.
    fn handle_breaches(&mut self) {
        let mut i = 0;
        while i < self.units.len() {
            let u = &self.units[i];
            let breached = match u.side {
                Side::Left => u.x >= FIELD_X_MAX,
                Side::Right => u.x <= FIELD_X_MIN,
            };
            if breached {
                let u = self.units.remove(i);
                let weight = u.breach_weight;
                let delta = match u.side {
                    Side::Left => weight,
                    Side::Right => -weight,
                };
                self.control = (self.control + delta).clamp(-100.0, 100.0);
                self.events.push(SimEvent::Breach { side: u.side, lane: u.lane, weight, control: self.control });
            } else {
                i += 1;
            }
        }
    }
}
