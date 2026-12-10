//! Integration tests for cooldown deployment, global cadence, auto-deploy, and
//! the Q Charge wave (SPEC §3.3–3.4).
//!
//! Battles are driven through the deployment API directly rather than
//! `BattleState::step`, because `step` also runs combat/projectile systems that
//! are out of this worker's scope.

use std::collections::BTreeMap;

use ironbanner::data::{FactionDef, UnitDef, UnitRole, WeaponKind};
use ironbanner::sim::deployment::{
    handle_commands, tick_auto_deploy, tick_cooldowns, trigger_charge, try_deploy,
};
use ironbanner::sim::{
    BattleConfig, BattleState, PlayerCommand, Side, SideState, SimEvent, CHARGE_BUFF_SEC,
    CHARGE_MAX, DT, GLOBAL_CADENCE, LANES,
};

fn unit(slot: usize, role: UnitRole, weapon: WeaponKind, cooldown_sec: f32) -> UnitDef {
    UnitDef {
        id: format!("unit-{slot}"),
        name: format!("Unit {slot}"),
        slot,
        role,
        weapon,
        hp: 100.0,
        armor: 3.0,
        attack: 20.0,
        armor_piercing: weapon == WeaponKind::Ranged,
        weapon_range: match weapon {
            WeaponKind::Melee => 30.0,
            WeaponKind::Ranged => 340.0,
            WeaponKind::Siege => 620.0,
        },
        speed: 60.0,
        cooldown_sec,
        breach_weight: 8.0,
        bounty_gold: 5,
        unlock_gold: 0,
        windup_sec: 0.3,
        recover_sec: 0.5,
        knockback: 6.0,
        knockback_resist: 0.1,
    }
}

/// Synthetic 6-unit faction: cooldowns match the Iron Crown ladder, weapons are
/// mixed Melee/Ranged/Siege, slots 5–6 are colossal.
fn faction(id: &str) -> FactionDef {
    let cooldowns = [1.8, 3.2, 3.6, 6.0, 8.5, 13.0];
    let roles = [
        UnitRole::Infantry,
        UnitRole::Archer,
        UnitRole::Reach,
        UnitRole::Cavalry,
        UnitRole::Tank,
        UnitRole::Siege,
    ];
    let weapons = [
        WeaponKind::Melee,
        WeaponKind::Ranged,
        WeaponKind::Melee,
        WeaponKind::Melee,
        WeaponKind::Melee,
        WeaponKind::Siege,
    ];
    let units = (0..6)
        .map(|i| unit(i + 1, roles[i], weapons[i], cooldowns[i]))
        .collect();
    FactionDef {
        id: id.to_string(),
        name: id.to_string(),
        tagline: String::new(),
        color: [40, 40, 40],
        accent: [200, 180, 120],
        units,
    }
}

fn battle() -> BattleState {
    BattleState::new(BattleConfig {
        left_faction: faction("test-left"),
        right_faction: faction("test-right"),
        left_unlocked: [true; 6],
        right_unlocked: [true; 6],
        left_upgrades: BTreeMap::new(),
        right_upgrades: BTreeMap::new(),
        upgrades: Vec::new(),
        seed: 0xC0FFEE,
    })
}

/// Advance cooldowns in fixed 1/60s steps, like the real loop does.
fn tick(side: &mut SideState, secs: f32) {
    let steps = (secs / DT).ceil().max(1.0) as u32;
    for _ in 0..steps {
        tick_cooldowns(side, DT);
    }
}

#[test]
fn test_cooldown_and_deploy() {
    let mut state = battle();
    assert_eq!(state.left.selected_lane, 3);

    assert!(try_deploy(&mut state, Side::Left));
    assert_eq!(state.units.len(), 1);
    assert_eq!(state.units[0].slot, 0);
    assert_eq!(state.units[0].lane, 3);
    assert_eq!(state.left.cooldowns[0], 1.8);
    assert_eq!(state.left.global_cadence, GLOBAL_CADENCE);

    // Global cadence swallows an immediate second tap.
    assert!(!try_deploy(&mut state, Side::Left));
    assert_eq!(state.units.len(), 1);

    // Cadence has cleared, but slot 0's own 1.8s cooldown is still ticking.
    tick(&mut state.left, GLOBAL_CADENCE + 0.05);
    assert_eq!(state.left.global_cadence, 0.0);
    assert!(state.left.cooldowns[0] > 0.0);
    assert!(!try_deploy(&mut state, Side::Left));
    assert_eq!(state.units.len(), 1);

    // Past 1.8s total the same slot recruits again.
    tick(&mut state.left, 1.8);
    assert_eq!(state.left.cooldowns[0], 0.0);
    assert!(try_deploy(&mut state, Side::Left));
    assert_eq!(state.units.len(), 2);
    assert!((state.left.cooldowns[0] - 1.8).abs() < 1e-3);

    // Slot 0 is cooling down, so a sibling slot with its own (longer) clock
    // becomes ready: cooldowns are strictly independent.
    tick(&mut state.left, GLOBAL_CADENCE + 0.05 + 1.3);
    assert!(state.left.cooldowns[0] > 0.0);
    assert_eq!(state.left.cooldowns[1], 0.0);

    handle_commands(&mut state, Side::Left, &[PlayerCommand::SelectUnit(1)]);
    assert!(try_deploy(&mut state, Side::Left));
    assert_eq!(state.units.len(), 3);
    assert_eq!(state.units[2].slot, 1);
    assert_eq!(state.units[2].lane, state.left.selected_lane);

    // Slot 0 is still blocked while slot 1 now sits on its own cooldown.
    handle_commands(&mut state, Side::Left, &[PlayerCommand::SelectUnit(0)]);
    assert!(!try_deploy(&mut state, Side::Left));
    assert_eq!(state.units.len(), 3);
}

#[test]
fn test_charge_wave_spawns_across_lanes() {
    let mut state = battle();
    state.left.charge = CHARGE_MAX;
    // A running cooldown on the selected slot must not block the Charge wave.
    state.left.cooldowns[0] = 0.5;

    handle_commands(
        &mut state,
        Side::Left,
        &[PlayerCommand::SelectUnit(0), PlayerCommand::Charge],
    );

    assert_eq!(state.units.len(), LANES);
    assert_eq!(state.left.charge, 0.0);

    let mut lanes: Vec<u8> = state.units.iter().map(|u| u.lane).collect();
    lanes.sort_unstable();
    assert_eq!(lanes, (0..LANES as u8).collect::<Vec<u8>>());

    for u in &state.units {
        assert_eq!(u.side, Side::Left);
        assert_eq!(u.slot, 0);
        assert_eq!(u.charge_buff_timer, CHARGE_BUFF_SEC);
        assert_eq!(u.x, Side::Left.spawn_x());
    }
    // Every wave member gets a distinct id from the shared allocator.
    let mut ids: Vec<u32> = state.units.iter().map(|u| u.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), LANES);

    assert!(state
        .events
        .contains(&SimEvent::ChargeActivated { side: Side::Left }));
    let charged_spawns = state
        .events
        .iter()
        .filter(|e| matches!(e, SimEvent::Spawn { charged: true, side: Side::Left, .. }))
        .count();
    assert_eq!(charged_spawns, LANES);

    // The wave neither consumes nor resets the selected slot's cooldown.
    assert_eq!(state.left.cooldowns[0], 0.5);
    assert_eq!(state.left.global_cadence, 0.0);
}

#[test]
fn test_charge_colossal_staggered() {
    let even: Vec<u8> = vec![0, 2, 4, 6];
    let odd: Vec<u8> = vec![1, 3, 5, 7];

    for seed in 1..=8u64 {
        let mut state = BattleState::new(BattleConfig {
            left_faction: faction("test-left"),
            right_faction: faction("test-right"),
            left_unlocked: [true; 6],
            right_unlocked: [true; 6],
            left_upgrades: BTreeMap::new(),
            right_upgrades: BTreeMap::new(),
            upgrades: Vec::new(),
            seed,
        });
        assert!(state.left.faction.units[4].is_colossal());
        state.left.charge = CHARGE_MAX;

        handle_commands(
            &mut state,
            Side::Left,
            &[PlayerCommand::SelectUnit(4), PlayerCommand::Charge],
        );

        assert_eq!(state.units.len(), 4, "colossal wave size for seed {seed}");
        let mut lanes: Vec<u8> = state.units.iter().map(|u| u.lane).collect();
        lanes.sort_unstable();
        assert!(
            lanes == even || lanes == odd,
            "colossal wave must stagger on one parity, got {lanes:?} for seed {seed}"
        );
        for u in &state.units {
            assert_eq!(u.slot, 4);
            assert_eq!(u.charge_buff_timer, CHARGE_BUFF_SEC);
        }
        assert_eq!(state.left.charge, 0.0);
    }
}

#[test]
fn test_charge_requires_full_meter() {
    let mut state = battle();
    state.left.charge = CHARGE_MAX - 0.1;

    assert!(!trigger_charge(&mut state, Side::Left));
    assert!(state.units.is_empty());
    assert!((state.left.charge - (CHARGE_MAX - 0.1)).abs() < 1e-4);
    assert!(!state
        .events
        .iter()
        .any(|e| matches!(e, SimEvent::ChargeActivated { .. })));

    // A locked slot refuses too, and still keeps the meter intact.
    let mut locked = battle();
    locked.left.charge = CHARGE_MAX;
    locked.left.unlocked[0] = false;

    assert!(!trigger_charge(&mut locked, Side::Left));
    assert!(locked.units.is_empty());
    assert_eq!(locked.left.charge, CHARGE_MAX);
}

#[test]
fn test_auto_deploy() {
    let mut state = battle();

    // Off by default: ticking auto-deploy deploys nothing.
    tick_auto_deploy(&mut state, Side::Left);
    assert!(state.units.is_empty());

    state.left.cooldowns[0] = 0.4;
    handle_commands(&mut state, Side::Left, &[PlayerCommand::ToggleAuto]);
    assert!(state.left.auto_deploy);

    // Still cooling: auto-deploy waits.
    tick_auto_deploy(&mut state, Side::Left);
    assert!(state.units.is_empty());

    tick(&mut state.left, 0.45);
    tick_auto_deploy(&mut state, Side::Left);
    assert_eq!(state.units.len(), 1);
    assert_eq!(state.units[0].slot, 0);

    // Global cadence re-gates the very next tick.
    tick_auto_deploy(&mut state, Side::Left);
    assert_eq!(state.units.len(), 1);

    // Past the cadence and the slot cooldown, auto-deploy fires again without
    // any Deploy command ever being issued.
    tick(&mut state.left, GLOBAL_CADENCE + 1.9);
    tick_auto_deploy(&mut state, Side::Left);
    assert_eq!(state.units.len(), 2);
    assert_eq!(state.units[1].slot, 0);
    assert_eq!(state.units[1].lane, state.left.selected_lane);
}

#[test]
fn test_unit_cycling_skips_locked_slots() {
    let mut state = battle();
    state.left.unlocked = [true, true, false, false, false, false];
    assert_eq!(state.left.selected_unit, 0);

    handle_commands(&mut state, Side::Left, &[PlayerCommand::UnitNext]);
    assert_eq!(state.left.selected_unit, 1);

    handle_commands(&mut state, Side::Left, &[PlayerCommand::UnitNext]);
    assert_eq!(state.left.selected_unit, 0, "must wrap over locked slots");

    handle_commands(&mut state, Side::Left, &[PlayerCommand::UnitPrev]);
    assert_eq!(state.left.selected_unit, 1, "prev must skip locked slots");
}
