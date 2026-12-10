//! Feedback channel from the pure sim to rendering/audio. Positions are in
//! logical 1280×720 space; `y` is the lane center plus the unit's jitter.

use super::{BattleOutcome, Side};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraitPulseKind {
    SeismicStomp,
    NecroticRaise,
    HellfireBlast,
    BloodlustKill,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SimEvent {
    /// A unit entered the field. `charged` marks Charge-wave spawns.
    Spawn { unit_id: u32, side: Side, lane: u8, x: f32, slot: usize, charged: bool },
    /// Damage landed (melee or projectile).
    Hit { attacker_id: u32, target_id: u32, side: Side, lane: u8, x: f32, y: f32, damage: f32, melee: bool },
    /// A unit died. `killer_side` receives bounty + Charge energy.
    Kill { unit_id: u32, side: Side, lane: u8, x: f32, y: f32, bounty: u32, killer_side: Side },
    ProjectileFired { proj_id: u32, side: Side, lane: u8, x: f32, y: f32, siege: bool },
    ProjectileImpact { proj_id: u32, side: Side, lane: u8, x: f32, siege: bool },
    /// A unit crossed the enemy camp edge.
    Breach { side: Side, lane: u8, weight: f32, control: f32 },
    ChargeActivated { side: Side },
    TraitPulse { side: Side, lane: u8, x: f32, kind: TraitPulseKind },
    BattleEnded { outcome: BattleOutcome },
}
