//! Cooldowns, global cadence, auto-deploy, and the Q Charge wave (SPEC §3.3–3.4).

use rand::Rng;
use std::collections::BTreeMap;

use crate::data::{FactionTrait, UnitDef};
use super::{
    BattleState, PlayerCommand, Side, SideState, SimEvent, UnitEntity, CHARGE_BUFF_SEC, CHARGE_MAX,
    GLOBAL_CADENCE, LANES,
};

/// Unit slots per faction roster (Tiers 1–6).
const SLOTS: usize = 6;
/// Highest lane index; lanes run 0 (top) ..= 7 (bottom).
const BOTTOM_LANE: u8 = LANES as u8 - 1;

/// Apply a batch of player/AI intents to one side's selection + actions.
///
/// Commands resolve in order, so `SelectUnit(4)` followed by `Deploy` deploys
/// slot 4. Out-of-range indices are ignored rather than panicking: the sim
/// never trusts an external intent.
pub fn handle_commands(state: &mut BattleState, side: Side, cmds: &[PlayerCommand]) {
    for cmd in cmds {
        match *cmd {
            // Lane 0 is the top lane, so "up" walks toward index 0.
            PlayerCommand::LaneUp => {
                let s = state.side_mut(side);
                s.selected_lane = s.selected_lane.saturating_sub(1).min(BOTTOM_LANE);
            }
            PlayerCommand::LaneDown => {
                let s = state.side_mut(side);
                s.selected_lane = s.selected_lane.saturating_add(1).min(BOTTOM_LANE);
            }
            PlayerCommand::UnitPrev => {
                let s = state.side_mut(side);
                let cur = s.selected_unit.min(SLOTS - 1);
                for offset in 1..=SLOTS {
                    let cand = (cur + SLOTS - offset) % SLOTS;
                    if s.unlocked[cand] {
                        s.selected_unit = cand;
                        break;
                    }
                }
            }
            PlayerCommand::UnitNext => {
                let s = state.side_mut(side);
                let cur = s.selected_unit.min(SLOTS - 1);
                for offset in 1..=SLOTS {
                    let cand = (cur + offset) % SLOTS;
                    if s.unlocked[cand] {
                        s.selected_unit = cand;
                        break;
                    }
                }
            }
            PlayerCommand::SelectUnit(i) => {
                if i < SLOTS {
                    state.side_mut(side).selected_unit = i;
                }
            }
            PlayerCommand::SelectLane(l) => {
                if (l as usize) < LANES {
                    state.side_mut(side).selected_lane = l;
                }
            }
            PlayerCommand::Deploy => {
                try_deploy(state, side);
            }
            PlayerCommand::Charge => {
                trigger_charge(state, side);
            }
            PlayerCommand::ToggleAuto => {
                let s = state.side_mut(side);
                s.auto_deploy = !s.auto_deploy;
            }
        }
    }
}

/// Decrement per-slot cooldowns and the global deploy cadence.
pub fn tick_cooldowns(side: &mut SideState, dt: f32) {
    if !(dt > 0.0) {
        return;
    }
    for cd in side.cooldowns.iter_mut() {
        *cd = (*cd - dt).max(0.0);
    }
    side.global_cadence = (side.global_cadence - dt).max(0.0);
}

/// When auto-deploy is on, deploy the highlighted unit the instant it is ready.
pub fn tick_auto_deploy(state: &mut BattleState, side: Side) {
    if !state.side(side).auto_deploy {
        return;
    }
    // `try_deploy` self-gates on unlocked/cooldown/cadence, so this is a no-op
    // whenever the highlighted slot is not actually ready.
    try_deploy(state, side);
}

/// Add Charge energy, clamped to 0..=CHARGE_MAX.
pub fn add_charge(side: &mut SideState, amount: f32) {
    side.charge = (side.charge + amount).clamp(0.0, super::CHARGE_MAX);
}

/// Selected slot clamped into the valid roster range.
fn selected_slot(state: &BattleState, side: Side) -> usize {
    state.side(side).selected_unit.min(SLOTS - 1)
}

/// Clone everything a spawn needs so the borrow on `state` is released.
/// Returns `None` when the faction does not actually own that slot.
fn spawn_materials(state: &BattleState, side: Side, slot: usize) -> Option<(UnitDef, BTreeMap<String, f32>)> {
    let s = state.side(side);
    Some((s.faction.units.get(slot)?.clone(), s.upgrade_effects.clone()))
}

/// Deploy the selected unit into the selected lane if unlocked + off cooldown
/// + cadence clear. Returns true when a unit actually spawned.
pub fn try_deploy(state: &mut BattleState, side: Side) -> bool {
    let slot = selected_slot(state, side);
    let (lane, ready) = {
        let s = state.side(side);
        let lane = s.selected_lane.min(BOTTOM_LANE);
        let ready = s.unlocked.get(slot).copied().unwrap_or(false)
            && s.cooldowns.get(slot).copied().unwrap_or(f32::INFINITY) <= 0.0
            && s.global_cadence <= 0.0;
        (lane, ready)
    };
    if !ready {
        return false;
    }

    let (def, effects) = match spawn_materials(state, side, slot) {
        Some(pair) => pair,
        None => return false,
    };
    let cooldown = state.side(side).effective_cooldown(slot);

    let id = state.alloc_id();
    let ambush = state.side(side).faction.faction_trait() == Some(FactionTrait::AmbushVolley);
    let mut unit = UnitEntity::from_def(&def, side, lane, id, &effects, &mut state.rng);
    unit.first_strike_ready = ambush;
    let x = unit.x;
    state.events.push(SimEvent::Spawn { unit_id: id, side, lane, x, slot, charged: false });
    state.units.push(unit);

    let s = state.side_mut(side);
    if let Some(cd) = s.cooldowns.get_mut(slot) {
        *cd = cooldown;
    }
    s.global_cadence = GLOBAL_CADENCE;
    true
}

/// Unleash the Charge wave at 100% meter. Returns true when triggered.
///
/// The wave floods the field for free: it ignores per-slot cooldowns and the
/// global cadence, but does not consume or reset the slot's cooldown.
pub fn trigger_charge(state: &mut BattleState, side: Side) -> bool {
    let slot = selected_slot(state, side);
    {
        let s = state.side(side);
        if s.charge < CHARGE_MAX || !s.unlocked.get(slot).copied().unwrap_or(false) {
            return false;
        }
    }

    let (def, effects) = match spawn_materials(state, side, slot) {
        Some(pair) => pair,
        None => return false,
    };

    // Tiers 5–6 are colossal: four heavies in staggered lanes so a single
    // Charge cannot stack a behemoth wall across every lane.
    let lanes: Vec<u8> = if def.is_colossal() {
        let start: u8 = if state.rng.gen_bool(0.5) { 0 } else { 1 };
        (0..4).map(|i| start + 2 * i).collect()
    } else {
        (0..LANES as u8).collect()
    };

    state.side_mut(side).charge = 0.0;
    state.events.push(SimEvent::ChargeActivated { side });

    let ambush = state.side(side).faction.faction_trait() == Some(FactionTrait::AmbushVolley);
    for lane in lanes {
        let id = state.alloc_id();
        let mut unit = UnitEntity::from_def(&def, side, lane, id, &effects, &mut state.rng);
        unit.charge_buff_timer = CHARGE_BUFF_SEC;
        unit.first_strike_ready = ambush;
        let x = unit.x;
        state.events.push(SimEvent::Spawn { unit_id: id, side, lane, x, slot, charged: true });
        state.units.push(unit);
    }
    true
}
