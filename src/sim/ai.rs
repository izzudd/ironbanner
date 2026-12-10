//! Tactical AI (SPEC §6). Plays by the exact same rules as humans: it only
//! emits PlayerCommands. Pure simulation — zero macroquad imports.

use crate::data::UnitRole;

use super::{
    BattleOutcome, BattleState, PlayerCommand, Side, CHARGE_MAX, FIELD_WIDTH, FIELD_X_MIN, LANES,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiDifficulty {
    Squire,
    Warlord,
    Tyrant,
}

impl AiDifficulty {
    fn interval(self) -> f32 {
        match self {
            AiDifficulty::Squire => 1.85,
            AiDifficulty::Warlord => 1.05,
            AiDifficulty::Tyrant => 0.55,
        }
    }

    fn startup_delay(self) -> f32 {
        match self {
            AiDifficulty::Squire => 2.2,
            AiDifficulty::Warlord => 1.4,
            AiDifficulty::Tyrant => 0.8,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AiController {
    pub side: Side,
    pub difficulty: AiDifficulty,
    /// Countdown to the next tactical evaluation.
    pub think_timer: f32,
    rng_state: u64,
}

impl AiController {
    pub fn new(side: Side, difficulty: AiDifficulty) -> Self {
        let side_bits = match side {
            Side::Left => 0x9E37_79B9_7F4A_7C15_u64,
            Side::Right => 0xBF58_476D_1CE4_E5B9_u64,
        };
        let diff_bits: u64 = match difficulty {
            AiDifficulty::Squire => 1,
            AiDifficulty::Warlord => 2,
            AiDifficulty::Tyrant => 3,
        };
        Self::with_seed(side, difficulty, side_bits ^ diff_bits.wrapping_mul(0x94D0_49BB_1331_11EB))
    }

    pub fn with_seed(side: Side, difficulty: AiDifficulty, seed: u64) -> Self {
        Self {
            side,
            difficulty,
            think_timer: difficulty.startup_delay(),
            rng_state: if seed == 0 { 0x517C_C1B7_2722_0A95 } else { seed },
        }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    fn next_usize(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            0
        } else {
            (self.next_u64() as usize) % bound
        }
    }

    /// Advance internal timers by dt; return commands to feed BattleState::step.
    pub fn update(&mut self, state: &BattleState, dt: f32) -> Vec<PlayerCommand> {
        if state.outcome != BattleOutcome::Ongoing {
            return Vec::new();
        }

        self.think_timer -= dt;
        if self.think_timer > 0.0 {
            return Vec::new();
        }
        self.think_timer = self.difficulty.interval();

        let my = state.side(self.side);

        // 1. Charge (`Q`) check when meter is full.
        if my.charge >= CHARGE_MAX {
            let charge_chance = match self.difficulty {
                AiDifficulty::Squire => 0.35,
                AiDifficulty::Warlord => 0.55,
                AiDifficulty::Tyrant => 1.0,
            };
            if self.next_f32() <= charge_chance {
                if let Some(slot) = self.pick_charge_slot(my) {
                    return vec![PlayerCommand::SelectUnit(slot), PlayerCommand::Charge];
                }
            }
        }

        // Human hesitation: Squire & Warlord occasionally pause a beat.
        let skip_chance = match self.difficulty {
            AiDifficulty::Squire => 0.30,
            AiDifficulty::Warlord => 0.15,
            AiDifficulty::Tyrant => 0.0,
        };
        if skip_chance > 0.0 && self.next_f32() < skip_chance {
            return Vec::new();
        }

        // 2. Ready unit check.
        if my.global_cadence > 0.0 {
            return Vec::new();
        }
        let mut ready_slots = [0usize; 6];
        let mut ready_count = 0usize;
        for s in 0..6 {
            if my.unlocked[s] && my.cooldowns[s] <= 0.0 {
                ready_slots[ready_count] = s;
                ready_count += 1;
            }
        }
        if ready_count == 0 {
            return Vec::new();
        }

        // 3. Per-lane threat scoring (0..LANES).
        let mut net_threat = [0.0f32; LANES];
        let mut enemy_threat = [0.0f32; LANES];
        let mut ally_power = [0.0f32; LANES];
        let mut has_fast_melee = [false; LANES];
        let mut has_ranged = [false; LANES];
        let mut has_ally_frontline = [false; LANES];

        for u in &state.units {
            if !u.is_alive() {
                continue;
            }
            let lane = u.lane as usize;
            if lane >= LANES {
                continue;
            }
            if u.side != self.side {
                let raw_prog = (u.x - FIELD_X_MIN) / FIELD_WIDTH;
                let progress = match self.side {
                    Side::Right => raw_prog,
                    Side::Left => 1.0 - raw_prog,
                }
                .clamp(0.0, 1.0);
                let threat = (0.25 + progress * progress) * (u.hp / 80.0 + u.breach_weight * 0.12);
                enemy_threat[lane] += threat;
                if matches!(u.role, UnitRole::Cavalry | UnitRole::Skirmisher) {
                    has_fast_melee[lane] = true;
                }
                if matches!(u.role, UnitRole::Archer | UnitRole::Mage | UnitRole::Siege) {
                    has_ranged[lane] = true;
                }
            } else {
                ally_power[lane] += u.hp / 90.0 + u.attack * 0.02;
                if matches!(
                    u.role,
                    UnitRole::Infantry | UnitRole::Tank | UnitRole::Behemoth | UnitRole::Reach | UnitRole::Breacher
                ) {
                    has_ally_frontline[lane] = true;
                }
            }
        }

        for lane in 0..LANES {
            net_threat[lane] = enemy_threat[lane] - ally_power[lane] * 0.65;
        }

        // 4. Lane selection.
        let best_lane = self.pick_lane(&net_threat, &ally_power);
        let l = best_lane as usize;

        // 5. Counter-unit selection.
        let jitter_amp = match self.difficulty {
            AiDifficulty::Squire => 2.0,
            AiDifficulty::Warlord => 0.6,
            AiDifficulty::Tyrant => 0.15,
        };

        let mut best_slot = ready_slots[0];
        let mut best_score = f32::NEG_INFINITY;

        for &slot in &ready_slots[..ready_count] {
            let def = &my.faction.units[slot];
            let mut score = slot as f32 * 0.45;

            if has_fast_melee[l] {
                match def.role {
                    UnitRole::Reach => score += 3.0,
                    UnitRole::Tank => score += 1.5,
                    _ => {}
                }
            }
            if has_ranged[l] {
                match def.role {
                    UnitRole::Cavalry => score += 3.0,
                    UnitRole::Tank => score += 2.0,
                    UnitRole::Skirmisher => score += 1.2,
                    _ => {}
                }
            }
            if has_ally_frontline[l] {
                match def.role {
                    UnitRole::Archer | UnitRole::Mage | UnitRole::Siege | UnitRole::Reach => {
                        score += 2.2;
                    }
                    _ => {}
                }
            }
            if enemy_threat[l] < 0.1 {
                score += def.breach_weight * 0.12;
                if matches!(
                    def.role,
                    UnitRole::Cavalry | UnitRole::Behemoth | UnitRole::Breacher | UnitRole::Siege
                ) {
                    score += 1.0;
                }
            }

            let jitter = (self.next_f32() * 2.0 - 1.0) * jitter_amp;
            score += jitter;
            if score > best_score {
                best_score = score;
                best_slot = slot;
            }
        }

        vec![
            PlayerCommand::SelectLane(best_lane),
            PlayerCommand::SelectUnit(best_slot),
            PlayerCommand::Deploy,
        ]
    }

    fn pick_charge_slot(&self, my: &super::SideState) -> Option<usize> {
        let max_slot = match self.difficulty {
            AiDifficulty::Squire => 0,
            AiDifficulty::Warlord => 2,
            AiDifficulty::Tyrant => 4,
        };
        for s in (0..=max_slot).rev() {
            if my.unlocked[s] {
                return Some(s);
            }
        }
        (0..6).find(|&s| my.unlocked[s])
    }

    fn pick_lane(&mut self, net_threat: &[f32; LANES], ally_power: &[f32; LANES]) -> u8 {
        let mut max_lane = 0usize;
        let mut max_threat = net_threat[0];
        for (lane, &t) in net_threat.iter().enumerate().skip(1) {
            if t > max_threat {
                max_threat = t;
                max_lane = lane;
            }
        }

        match self.difficulty {
            AiDifficulty::Squire => {
                if self.next_f32() < 0.55 || max_threat <= 0.1 {
                    self.next_usize(LANES) as u8
                } else {
                    max_lane as u8
                }
            }
            AiDifficulty::Warlord => {
                if self.next_f32() < 0.25 {
                    self.next_usize(LANES) as u8
                } else if max_threat > 0.25 {
                    max_lane as u8
                } else {
                    // Reinforce an existing push or pick a random lane.
                    let mut best_ally_lane = None;
                    let mut best_ally = 0.2f32;
                    for (lane, &ap) in ally_power.iter().enumerate() {
                        if ap > best_ally {
                            best_ally = ap;
                            best_ally_lane = Some(lane as u8);
                        }
                    }
                    best_ally_lane.unwrap_or_else(|| self.next_usize(LANES) as u8)
                }
            }
            AiDifficulty::Tyrant => {
                if max_threat > 0.18 {
                    max_lane as u8
                } else {
                    // Concentrate pressure onto 2-3 focus lanes (lane % 3 == 1 or existing ally push).
                    let mut best_focus = None;
                    let mut best_val = 0.15f32;
                    for (lane, &ap) in ally_power.iter().enumerate() {
                        let focus_bonus = if lane % 3 == 1 { 0.4 } else { 0.0 };
                        if ap + focus_bonus > best_val && ap > 0.05 {
                            best_val = ap + focus_bonus;
                            best_focus = Some(lane as u8);
                        }
                    }
                    if let Some(l) = best_focus {
                        l
                    } else {
                        const FOCUS_LANES: [u8; 3] = [1, 4, 7];
                        FOCUS_LANES[self.next_usize(FOCUS_LANES.len())]
                    }
                }
            }
        }
    }
}
