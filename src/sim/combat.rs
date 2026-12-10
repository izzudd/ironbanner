//! Same-lane targeting, reach/pike-stacking, armor formula, knockback,
//! the Marching→Windup→Recovering→Dying state machine, and all 6 faction gimmicks
//! (SPEC §3.5). Pure simulation — zero macroquad imports.

use super::deployment;
use super::events::{SimEvent, TraitPulseKind};
use super::unit::{UnitAnimState, UnitEntity};
use super::{
    lane_y, BattleState, Side, CHARGE_PER_KILL, CHARGE_PER_LOSS, FIELD_X_MAX, FIELD_X_MIN, LANES,
};
use crate::data::{FactionTrait, WeaponKind};

/// Seconds a corpse lingers before the sim drops it.
const DEATH_FADE_SEC: f32 = 2.0;
/// White hit-flash duration consumed by the renderer.
const HIT_FLASH_SEC: f32 = 0.08;

const SHIELD_WALL_RADIUS: f32 = 65.0;
const SHIELD_WALL_ARMOR: f32 = 2.0;
const SHIELD_WALL_KB_RESIST: f32 = 0.45;
const AMBUSH_THREAT_RADIUS: f32 = 140.0;
const SEISMIC_RADIUS: f32 = 55.0;
const HELLFIRE_DURATION: f32 = 3.0;
const HELLFIRE_DPS: f32 = 4.5;
const HELLFIRE_BLAST_RADIUS: f32 = 50.0;
const HELLFIRE_BLAST_DAMAGE: f32 = 18.0;

/// armor_mitigation = clamp(armor * 0.08, 0, 0.65); AP multiplies it by 0.4.
pub fn armor_mitigation(armor: f32, armor_piercing: bool) -> f32 {
    let mut mitigation = (armor * 0.08).clamp(0.0, 0.65);
    if armor_piercing {
        mitigation *= 0.4;
    }
    mitigation
}

/// effective_damage = max(1.0, attack * (1 - mitigation)).
pub fn effective_damage(attack: f32, armor: f32, armor_piercing: bool) -> f32 {
    (attack * (1.0 - armor_mitigation(armor, armor_piercing))).max(1.0)
}

/// Apply Hellfire burn (4.5 armor-ignoring DPS for 3s) to a living target.
pub fn apply_hellfire(state: &mut BattleState, target_id: u32, source_side: Side) {
    if let Some(u) = state.units.iter_mut().find(|u| u.id == target_id && u.is_alive()) {
        u.burn_timer = HELLFIRE_DURATION;
        u.burn_dps = HELLFIRE_DPS;
        u.burn_source_side = Some(source_side);
    }
}

/// Everything the state machine reads from a unit before it starts mutating
/// the battlefield. Copy-only so no borrow outlives the snapshot.
#[derive(Clone, Copy)]
struct UnitSnapshot {
    id: u32,
    side: Side,
    lane: u8,
    slot: usize,
    x: f32,
    state: UnitAnimState,
    timer: f32,
    weapon: WeaponKind,
    target_id: Option<u32>,
    speed: f32,
    speed_mult: f32,
    cadence_mult: f32,
    windup: f32,
    recover: f32,
    range: f32,
    attack: f32,
    armor_piercing: bool,
    knockback: f32,
    first_strike_ready: bool,
}

impl UnitSnapshot {
    fn of(u: &UnitEntity) -> Self {
        Self {
            id: u.id,
            side: u.side,
            lane: u.lane,
            slot: u.slot,
            x: u.x,
            state: u.state,
            timer: u.state_timer,
            weapon: u.weapon,
            target_id: u.target_id,
            speed: u.speed,
            speed_mult: u.speed_mult(),
            cadence_mult: u.attack_cadence_mult(),
            windup: u.windup_sec,
            recover: u.recover_sec,
            range: u.weapon_range,
            attack: u.attack,
            armor_piercing: u.armor_piercing,
            knockback: u.knockback * u.knockback_mult(),
            first_strike_ready: u.first_strike_ready,
        }
    }
}

/// Closest living enemy in `lane` strictly ahead of `x` and within `range`.
fn nearest_enemy_ahead(units: &[UnitEntity], side: Side, lane: u8, x: f32, range: f32) -> Option<u32> {
    let dir = side.dir();
    let mut best: Option<(f32, u32)> = None;
    for enemy in units {
        if enemy.side == side || enemy.lane != lane || !enemy.is_alive() {
            continue;
        }
        let forward = (enemy.x - x) * dir;
        if forward <= 0.0 || forward > range {
            continue;
        }
        let closer = match best {
            Some((dist, _)) => forward < dist,
            None => true,
        };
        if closer {
            best = Some((forward, enemy.id));
        }
    }
    best.map(|(_, id)| id)
}

/// The locked target still alive, still in the same lane, still within reach.
/// Distance is absolute: knockback may have shoved it past the attacker.
fn still_targetable(units: &[UnitEntity], side: Side, target_id: u32, lane: u8, x: f32, range: f32) -> bool {
    units.iter().any(|u| {
        u.id == target_id
            && u.side != side
            && u.lane == lane
            && u.is_alive()
            && (u.x - x).abs() <= range
    })
}

fn has_enemy_within(units: &[UnitEntity], side: Side, lane: u8, x: f32, radius: f32) -> bool {
    units.iter().any(|u| {
        u.side != side && u.lane == lane && u.is_alive() && (u.x - x).abs() <= radius
    })
}

fn update_shield_walls(state: &mut BattleState) {
    let left_sw = state.left.faction.faction_trait() == Some(FactionTrait::ShieldWall);
    let right_sw = state.right.faction.faction_trait() == Some(FactionTrait::ShieldWall);
    if !left_sw && !right_sw {
        return;
    }
    let n = state.units.len();
    for i in 0..n {
        let (side, lane, x, alive) = {
            let u = &state.units[i];
            (u.side, u.lane, u.x, u.is_alive())
        };
        let has_trait = match side {
            Side::Left => left_sw,
            Side::Right => right_sw,
        };
        if !alive || !has_trait {
            state.units[i].shield_wall_active = false;
            continue;
        }
        let linked = (0..n).any(|j| {
            if j == i {
                return false;
            }
            let o = &state.units[j];
            o.is_alive() && o.side == side && o.lane == lane && (o.x - x).abs() <= SHIELD_WALL_RADIUS
        });
        state.units[i].shield_wall_active = linked;
    }
}

fn tick_hellfire_burns(state: &mut BattleState, dt: f32) {
    if !(dt > 0.0) {
        return;
    }
    let mut burn_kills: Vec<(u32, Side)> = Vec::new();
    for u in &mut state.units {
        if !u.is_alive() || u.burn_timer <= 0.0 {
            continue;
        }
        u.burn_timer = (u.burn_timer - dt).max(0.0);
        u.hp -= u.burn_dps * dt;
        if u.hp <= 0.0 {
            burn_kills.push((u.id, u.burn_source_side.unwrap_or_else(|| u.side.other())));
        }
    }
    for (target_id, killer_side) in burn_kills {
        if let Some(idx) = state.units.iter().position(|u| u.id == target_id && u.is_alive()) {
            kill_unit(state, idx, 0, killer_side);
        }
    }
}

/// Advance every unit's state machine, movement, and melee attacks by dt.
/// Ranged attacks fire projectiles via `projectile::fire_projectile`.
pub fn step_combat(state: &mut BattleState, dt: f32) {
    update_shield_walls(state);
    tick_hellfire_burns(state, dt);

    let left_trait = state.left.faction.faction_trait();
    let right_trait = state.right.faction.faction_trait();

    // Note: Necrotic Tide may push raised thralls onto `state.units` mid-loop,
    // so iterate only up to the initial count this tick.
    let initial_len = state.units.len();
    for i in 0..initial_len {
        {
            let u = &mut state.units[i];
            u.hit_flash = (u.hit_flash - dt).max(0.0);
            u.charge_buff_timer = (u.charge_buff_timer - dt).max(0.0);
        }
        let snap = UnitSnapshot::of(&state.units[i]);
        let my_trait = match snap.side {
            Side::Left => left_trait,
            Side::Right => right_trait,
        };

        match snap.state {
            UnitAnimState::Dying => {
                state.units[i].state_timer = snap.timer - dt;
            }

            UnitAnimState::Marching => {
                match nearest_enemy_ahead(&state.units, snap.side, snap.lane, snap.x, snap.range) {
                    Some(enemy_id) => {
                        let u = &mut state.units[i];
                        u.state = UnitAnimState::Windup;
                        u.state_timer = snap.windup / snap.cadence_mult;
                        u.target_id = Some(enemy_id);
                    }
                    None => {
                        // Friendly units never block one another, so long-reach
                        // units can stack behind a shield wall and poke past it.
                        let u = &mut state.units[i];
                        u.x = (u.x + snap.side.dir() * snap.speed * snap.speed_mult * dt)
                            .clamp(FIELD_X_MIN - 1.0, FIELD_X_MAX + 1.0);
                    }
                }
            }

            UnitAnimState::Windup => {
                let remaining = snap.timer - dt;
                if remaining > 0.0 {
                    state.units[i].state_timer = remaining;
                    continue;
                }
                let target = snap.target_id.filter(|id| {
                    still_targetable(&state.units, snap.side, *id, snap.lane, snap.x, snap.range)
                });
                match target {
                    Some(target_id) => {
                        match snap.weapon {
                            WeaponKind::Melee => {
                                let mut raw_atk = snap.attack;
                                if snap.first_strike_ready {
                                    raw_atk *= 1.45;
                                    state.units[i].first_strike_ready = false;
                                }
                                damage_unit(
                                    state,
                                    snap.id,
                                    snap.side,
                                    target_id,
                                    raw_atk,
                                    snap.armor_piercing,
                                    snap.knockback,
                                    true,
                                );
                                if my_trait == Some(FactionTrait::HellfireDetonation) {
                                    apply_hellfire(state, target_id, snap.side);
                                }
                                if my_trait == Some(FactionTrait::SeismicStomp) {
                                    let hits = state.units[i].melee_hits_landed.wrapping_add(1);
                                    state.units[i].melee_hits_landed = hits;
                                    if hits % 3 == 0 {
                                        trigger_seismic_stomp(
                                            state,
                                            snap.id,
                                            snap.side,
                                            snap.lane,
                                            snap.slot,
                                            target_id,
                                            snap.attack,
                                        );
                                    }
                                }
                            }
                            WeaponKind::Ranged | WeaponKind::Siege => {
                                super::projectile::fire_projectile(state, snap.id, target_id)
                            }
                        }
                        let mut recover = snap.recover / snap.cadence_mult;
                        if my_trait == Some(FactionTrait::AmbushVolley)
                            && snap.weapon == WeaponKind::Ranged
                            && !has_enemy_within(
                                &state.units,
                                snap.side,
                                snap.lane,
                                snap.x,
                                AMBUSH_THREAT_RADIUS,
                            )
                        {
                            recover *= 0.80;
                        }
                        let u = &mut state.units[i];
                        u.state = UnitAnimState::Recovering;
                        u.state_timer = recover;
                        u.target_id = None;
                    }
                    None => {
                        let u = &mut state.units[i];
                        u.state = UnitAnimState::Marching;
                        u.state_timer = 0.0;
                        u.target_id = None;
                    }
                }
            }

            UnitAnimState::Recovering => {
                let remaining = snap.timer - dt;
                if remaining <= 0.0 {
                    let u = &mut state.units[i];
                    u.state = UnitAnimState::Marching;
                    u.state_timer = 0.0;
                    u.target_id = None;
                } else {
                    state.units[i].state_timer = remaining;
                }
            }
        }
    }

    state
        .units
        .retain(|u| u.state != UnitAnimState::Dying || u.state_timer > 0.0);
}

#[allow(clippy::too_many_arguments)]
fn trigger_seismic_stomp(
    state: &mut BattleState,
    attacker_id: u32,
    attacker_side: Side,
    lane: u8,
    slot: usize,
    primary_target_id: u32,
    base_attack: f32,
) {
    let center_x = state
        .units
        .iter()
        .find(|u| u.id == primary_target_id)
        .map(|u| u.x)
        .unwrap_or_else(|| {
            state
                .units
                .iter()
                .find(|u| u.id == attacker_id)
                .map(|u| u.x)
                .unwrap_or(0.0)
        });

    state.events.push(SimEvent::TraitPulse {
        side: attacker_side,
        lane,
        x: center_x,
        kind: TraitPulseKind::SeismicStomp,
    });

    let mut targets: Vec<(u32, f32)> = state
        .units
        .iter()
        .filter(|u| {
            u.is_alive()
                && u.side != attacker_side
                && u.lane == lane
                && u.id != primary_target_id
                && (u.x - center_x).abs() <= SEISMIC_RADIUS
        })
        .map(|u| (u.id, base_attack * 0.45))
        .collect();

    if slot >= 4 {
        for adj in [lane.checked_sub(1), lane.checked_add(1)]
            .into_iter()
            .flatten()
        {
            if (adj as usize) < LANES {
                targets.extend(
                    state
                        .units
                        .iter()
                        .filter(|u| {
                            u.is_alive()
                                && u.side != attacker_side
                                && u.lane == adj
                                && (u.x - center_x).abs() <= SEISMIC_RADIUS
                        })
                        .map(|u| (u.id, base_attack * 0.30)),
                );
            }
        }
    }

    for (tid, dmg) in targets {
        damage_unit(state, attacker_id, attacker_side, tid, dmg, false, 14.0, false);
    }
}

/// Apply one instance of damage from `attacker_side` to `target_id`:
/// mitigation, HP loss, hit-flash, knockback shove (scaled by the victim's
/// knockback_resist), and — on death — the Dying state, Kill event, bounty
/// gold, Charge energy, and death-triggered faction traits.
#[allow(clippy::too_many_arguments)] // signature is the locked cross-module contract
pub fn damage_unit(
    state: &mut BattleState,
    attacker_id: u32,
    attacker_side: Side,
    target_id: u32,
    raw_damage: f32,
    armor_piercing: bool,
    knockback: f32,
    melee: bool,
) {
    let Some(index) = state.units.iter().position(|u| u.id == target_id) else {
        return;
    };
    if state.units[index].state == UnitAnimState::Dying {
        return;
    }

    let (victim_side, lane, armor, resist) = {
        let t = &state.units[index];
        let bonus_armor = if t.shield_wall_active { SHIELD_WALL_ARMOR } else { 0.0 };
        let bonus_resist = if t.shield_wall_active { SHIELD_WALL_KB_RESIST } else { 0.0 };
        (
            t.side,
            t.lane,
            t.armor + bonus_armor,
            (t.knockback_resist + bonus_resist).clamp(0.0, 0.90),
        )
    };
    let damage = effective_damage(raw_damage, armor, armor_piercing);

    let (x, y, hp) = {
        let t = &mut state.units[index];
        t.hp -= damage;
        t.hit_flash = HIT_FLASH_SEC;
        // Backward is away from the victim's own camp edge.
        t.x = (t.x - victim_side.dir() * knockback * (1.0 - resist))
            .clamp(FIELD_X_MIN, FIELD_X_MAX);
        (t.x, lane_y(lane) + t.y_jitter, t.hp)
    };

    state.events.push(SimEvent::Hit {
        attacker_id,
        target_id,
        side: attacker_side,
        lane,
        x,
        y,
        damage,
        melee,
    });

    if hp > 0.0 {
        return;
    }

    kill_unit(state, index, attacker_id, attacker_side);
}

fn kill_unit(state: &mut BattleState, index: usize, attacker_id: u32, killer_side: Side) {
    let (victim_id, victim_side, lane, x, y, bounty, was_burning) = {
        let t = &mut state.units[index];
        if t.state == UnitAnimState::Dying {
            return;
        }
        let was_burning = t.burn_timer > 0.0;
        // Clear burn_timer immediately before any splash to prevent infinite recursion.
        t.burn_timer = 0.0;
        t.state = UnitAnimState::Dying;
        t.state_timer = DEATH_FADE_SEC;
        t.target_id = None;
        (t.id, t.side, t.lane, t.x, lane_y(t.lane) + t.y_jitter, t.bounty_gold, was_burning)
    };

    state.events.push(SimEvent::Kill {
        unit_id: victim_id,
        side: victim_side,
        lane,
        x,
        y,
        bounty,
        killer_side,
    });

    // Charge amounts are resolved before taking the mutable side borrows.
    let killer_energy = CHARGE_PER_KILL * state.side(killer_side).effect("charge_gain_mult", 1.0);
    let victim_energy = CHARGE_PER_LOSS * state.side(victim_side).effect("charge_gain_mult", 1.0);
    {
        let killer = state.side_mut(killer_side);
        killer.gold += bounty;
        killer.kills += 1;
        killer.trait_kill_counter += 1;
    }
    state.side_mut(victim_side).losses += 1;
    deployment::add_charge(state.side_mut(killer_side), killer_energy);
    deployment::add_charge(state.side_mut(victim_side), victim_energy);

    let killer_trait = state.side(killer_side).faction.faction_trait();

    // Frostfang Clans: Bloodlust — heal 10% Max HP & gain up to 3 fury stacks.
    if killer_trait == Some(FactionTrait::Bloodlust) && attacker_id != 0 {
        if let Some(attacker) = state
            .units
            .iter_mut()
            .find(|u| u.id == attacker_id && u.is_alive())
        {
            attacker.hp = (attacker.hp + attacker.max_hp * 0.10).min(attacker.max_hp);
            attacker.bloodlust_stacks = (attacker.bloodlust_stacks + 1).min(2);
            let ax = attacker.x;
            let alane = attacker.lane;
            state.events.push(SimEvent::TraitPulse {
                side: killer_side,
                lane: alane,
                x: ax,
                kind: TraitPulseKind::BloodlustKill,
            });
        }
    }

    // Ashen Covenant: Necrotic Tide — every 2nd enemy slain rises as a Risen Thrall.
    if killer_trait == Some(FactionTrait::NecroticTide)
        && state.side(killer_side).trait_kill_counter % 2 == 0
    {
        if let Some(def) = state.side(killer_side).faction.units.first().cloned() {
            let effects = state.side(killer_side).upgrade_effects.clone();
            let id = state.alloc_id();
            let mut thrall =
                UnitEntity::from_def(&def, killer_side, lane, id, &effects, &mut state.rng);
            thrall.x = x.clamp(FIELD_X_MIN + 24.0, FIELD_X_MAX - 24.0);
            thrall.hp = thrall.max_hp * 0.70;
            thrall.bounty_gold = 3;
            thrall.raised = true;
            let spawn_x = thrall.x;
            state.units.push(thrall);
            state.events.push(SimEvent::Spawn {
                unit_id: id,
                side: killer_side,
                lane,
                x: spawn_x,
                slot: 0,
                charged: false,
            });
            state.events.push(SimEvent::TraitPulse {
                side: killer_side,
                lane,
                x: spawn_x,
                kind: TraitPulseKind::NecroticRaise,
            });
        }
    }

    // Cinderborn Pact: Hellfire Detonation — burning enemies explode on death.
    if was_burning {
        state.events.push(SimEvent::TraitPulse {
            side: killer_side,
            lane,
            x,
            kind: TraitPulseKind::HellfireBlast,
        });
        let blast_targets: Vec<u32> = state
            .units
            .iter()
            .filter(|u| {
                u.is_alive()
                    && u.side == victim_side
                    && (u.lane == lane)
                    && (u.x - x).abs() <= HELLFIRE_BLAST_RADIUS
            })
            .map(|u| u.id)
            .collect();
        for tid in blast_targets {
            damage_unit(
                state,
                0,
                killer_side,
                tid,
                HELLFIRE_BLAST_DAMAGE,
                false,
                8.0,
                false,
            );
        }
    }
}
