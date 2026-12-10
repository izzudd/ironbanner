//! Ballistic projectiles + Tier-6 siege splash (SPEC §3.5).

use crate::data::{FactionTrait, WeaponKind};

use super::combat;
use super::events::SimEvent;
use super::{lane_y, BattleState, Side, LANES};

/// Flight duration = clamp(distance / PROJ_SPEED, 0.25, 1.6) seconds.
pub const PROJ_SPEED: f32 = 480.0;
/// Peak arc height: arrows 18px, siege boulders 64px.
pub const ARROW_ARC: f32 = 18.0;
pub const SIEGE_ARC: f32 = 64.0;
/// Siege primary impact radius along x in the target lane.
pub const SIEGE_RADIUS: f32 = 36.0;

/// How far from the impact point a single-target shot can still find a victim.
const IMPACT_TOLERANCE: f32 = 24.0;

/// One arrow/bolt/fireball/boulder in flight. Position is derived from `t`:
/// x lerps start_x→target_x; y follows a parabolic arc above the lane.
#[derive(Debug, Clone)]
pub struct Projectile {
    pub id: u32,
    pub side: Side,
    pub lane: u8,
    pub attacker_id: u32,
    pub start_x: f32,
    pub target_x: f32,
    /// 0..1 flight progress.
    pub t: f32,
    pub duration: f32,
    /// Peak arc height in px above the lane center.
    pub arc_height: f32,
    pub damage: f32,
    pub armor_piercing: bool,
    /// Raw knockback force on impact (Charge buff baked in at fire time).
    pub knockback: f32,
    /// WeaponKind::Siege shots splash into lane ±1 at 50%.
    pub siege: bool,
    /// Cinderborn Pact: applies Hellfire DoT on impact.
    pub apply_hellfire: bool,
}

impl Projectile {
    /// Current logical position (x, y) including the ballistic arc.
    pub fn pos(&self) -> (f32, f32) {
        let x = self.start_x + (self.target_x - self.start_x) * self.t;
        let y = super::lane_y(self.lane) - self.arc_height * 4.0 * self.t * (1.0 - self.t);
        (x, y)
    }
}

/// Launch a projectile from attacker toward the target's current position.
pub fn fire_projectile(state: &mut BattleState, attacker_id: u32, target_id: u32) {
    let attacker = match state
        .units
        .iter_mut()
        .find(|u| u.id == attacker_id && u.is_alive())
    {
        Some(u) => {
            let mult = if u.first_strike_ready {
                u.first_strike_ready = false;
                1.45
            } else {
                1.0
            };
            (
                u.side,
                u.lane,
                u.x,
                u.y_jitter,
                u.weapon,
                u.attack * mult,
                u.armor_piercing,
                u.knockback * u.knockback_mult(),
            )
        }
        None => return,
    };
    let target_x = match state.units.iter().find(|u| u.id == target_id && u.is_alive()) {
        Some(u) => u.x,
        None => return,
    };

    let (side, lane, start_x, y_jitter, weapon, damage, armor_piercing, knockback) = attacker;
    let siege = weapon == WeaponKind::Siege;
    let apply_hellfire =
        state.side(side).faction.faction_trait() == Some(FactionTrait::HellfireDetonation);
    let duration = ((target_x - start_x).abs() / PROJ_SPEED).clamp(0.25, 1.6);

    let proj_id = state.alloc_id();
    state.projectiles.push(Projectile {
        id: proj_id,
        side,
        lane,
        attacker_id,
        start_x,
        target_x,
        t: 0.0,
        duration,
        arc_height: if siege { SIEGE_ARC } else { ARROW_ARC },
        damage,
        armor_piercing,
        knockback,
        siege,
        apply_hellfire,
    });
    state.events.push(SimEvent::ProjectileFired {
        proj_id,
        side,
        lane,
        x: start_x,
        y: lane_y(lane) + y_jitter,
        siege,
    });
}

/// Advance flights; resolve impacts (single-target for arrows/bolts,
/// radius-36 primary + 50% lane±1 splash for siege) via combat::damage_unit.
pub fn step_projectiles(state: &mut BattleState, dt: f32) {
    let mut i = 0;
    while i < state.projectiles.len() {
        let landed = {
            let p = &mut state.projectiles[i];
            p.t += dt / p.duration.max(1e-3);
            p.t >= 1.0
        };
        if !landed {
            i += 1;
            continue;
        }
        // Remove before resolving so the damage pass may freely borrow `state`.
        let shot = state.projectiles.remove(i);
        resolve_impact(state, &shot);
    }
}

fn resolve_impact(state: &mut BattleState, shot: &Projectile) {
    state.events.push(SimEvent::ProjectileImpact {
        proj_id: shot.id,
        side: shot.side,
        lane: shot.lane,
        x: shot.target_x,
        siege: shot.siege,
    });
    if shot.siege {
        siege_splash(state, shot);
    } else {
        strike_single(state, shot);
    }
}

/// Arrows and bolts hit the closest enemy still standing at the impact point;
/// if the target slipped away or fell, the shot is spent.
fn strike_single(state: &mut BattleState, shot: &Projectile) {
    let victim = nearest_enemy(state, shot.side.other(), shot.lane, shot.target_x, IMPACT_TOLERANCE);
    if let Some(target_id) = victim {
        combat::damage_unit(
            state,
            shot.attacker_id,
            shot.side,
            target_id,
            shot.damage,
            shot.armor_piercing,
            shot.knockback,
            false,
        );
        if shot.apply_hellfire {
            combat::apply_hellfire(state, target_id, shot.side);
        }
    }
}

/// Siege boulders crush the primary lane at full damage and both adjacent
/// lanes at half damage within `SIEGE_RADIUS` of the impact x.
fn siege_splash(state: &mut BattleState, shot: &Projectile) {
    let foe = shot.side.other();
    let mut hits: Vec<(u32, f32)> = enemies_in_radius(state, foe, shot.lane, shot.target_x, SIEGE_RADIUS)
        .into_iter()
        .map(|id| (id, shot.damage))
        .collect();

    for lane in [shot.lane.checked_sub(1), shot.lane.checked_add(1)].into_iter().flatten() {
        if (lane as usize) < LANES {
            hits.extend(
                enemies_in_radius(state, foe, lane, shot.target_x, SIEGE_RADIUS)
                    .into_iter()
                    .map(|id| (id, shot.damage * 0.5)),
            );
        }
    }

    for (target_id, damage) in hits {
        combat::damage_unit(
            state,
            shot.attacker_id,
            shot.side,
            target_id,
            damage,
            shot.armor_piercing,
            shot.knockback,
            false,
        );
        if shot.apply_hellfire {
            combat::apply_hellfire(state, target_id, shot.side);
        }
    }
}

/// Closest living enemy of `side` in `lane` within `radius` px of `x`.
fn nearest_enemy(state: &BattleState, side: Side, lane: u8, x: f32, radius: f32) -> Option<u32> {
    state
        .units
        .iter()
        .filter(|u| u.is_alive() && u.side == side && u.lane == lane && (u.x - x).abs() <= radius)
        .min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
        .map(|u| u.id)
}

/// Every living enemy of `side` in `lane` within `radius` px of `x`.
fn enemies_in_radius(state: &BattleState, side: Side, lane: u8, x: f32, radius: f32) -> Vec<u32> {
    state
        .units
        .iter()
        .filter(|u| u.is_alive() && u.side == side && u.lane == lane && (u.x - x).abs() <= radius)
        .map(|u| u.id)
        .collect()
}
