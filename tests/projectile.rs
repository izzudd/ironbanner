//! Integration tests for ballistic projectiles and siege lane±1 splash
//! (SPEC §3.5).
//!
//! Projectiles are driven directly through `fire_projectile` /
//! `step_projectiles` rather than `BattleState::step`, so this worker's tests
//! never depend on the combat state machine.

use std::collections::BTreeMap;

use ironbanner::data::{FactionDef, UnitDef, UnitRole, WeaponKind};
use ironbanner::sim::projectile::{
    fire_projectile, step_projectiles, Projectile, ARROW_ARC, PROJ_SPEED, SIEGE_ARC,
};
use ironbanner::sim::{
    lane_y, BattleConfig, BattleState, Side, SimEvent, UnitAnimState, UnitEntity, DT,
};

fn unit_def(slot: usize, role: UnitRole, weapon: WeaponKind) -> UnitDef {
    UnitDef {
        id: format!("unit-{slot}"),
        name: format!("Unit {slot}"),
        slot,
        role,
        weapon,
        hp: 100.0,
        armor: 0.0,
        attack: 20.0,
        armor_piercing: weapon == WeaponKind::Ranged,
        weapon_range: match weapon {
            WeaponKind::Melee => 30.0,
            WeaponKind::Ranged => 340.0,
            WeaponKind::Siege => 620.0,
        },
        speed: 60.0,
        cooldown_sec: 3.0,
        breach_weight: 8.0,
        bounty_gold: 5,
        unlock_gold: 0,
        windup_sec: 0.3,
        recover_sec: 0.5,
        knockback: 6.0,
        knockback_resist: 0.0,
    }
}

fn faction(id: &str) -> FactionDef {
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
    let units = (0..6).map(|i| unit_def(i + 1, roles[i], weapons[i])).collect();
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
        seed: 0x5EED,
    })
}

/// Fully specified soldier placed straight onto the field (no spawn RNG).
#[allow(clippy::too_many_arguments)]
fn soldier(
    id: u32,
    side: Side,
    lane: u8,
    x: f32,
    weapon: WeaponKind,
    attack: f32,
    hp: f32,
    armor: f32,
) -> UnitEntity {
    UnitEntity {
        id,
        side,
        lane,
        slot: 0,
        role: match weapon {
            WeaponKind::Melee => UnitRole::Infantry,
            WeaponKind::Ranged => UnitRole::Archer,
            WeaponKind::Siege => UnitRole::Siege,
        },
        weapon,
        x,
        y_jitter: 0.0,
        hp,
        max_hp: hp,
        attack,
        armor,
        armor_piercing: false,
        speed: 0.0,
        weapon_range: match weapon {
            WeaponKind::Melee => 30.0,
            WeaponKind::Ranged => 340.0,
            WeaponKind::Siege => 620.0,
        },
        knockback: 0.0,
        knockback_resist: 0.0,
        breach_weight: 8.0,
        bounty_gold: 5,
        windup_sec: 0.3,
        recover_sec: 0.5,
        state: UnitAnimState::Marching,
        state_timer: 0.0,
        target_id: None,
        charge_buff_timer: 0.0,
        hit_flash: 0.0,
        first_strike_ready: false,
        bloodlust_stacks: 0,
        melee_hits_landed: 0,
        burn_timer: 0.0,
        burn_dps: 0.0,
        burn_source_side: None,
        shield_wall_active: false,
        raised: false,
    }
}

fn hp_of(state: &BattleState, id: u32) -> f32 {
    state
        .units
        .iter()
        .find(|u| u.id == id)
        .unwrap_or_else(|| panic!("unit {id} vanished"))
        .hp
}

/// Fly every projectile to impact, with a hard guard against runaway loops.
fn fly_to_impact(state: &mut BattleState) {
    let mut guard = 0;
    while !state.projectiles.is_empty() {
        step_projectiles(state, DT);
        guard += 1;
        assert!(guard <= 60 * 5, "projectiles never landed");
    }
}

#[test]
fn test_arrow_flight_and_impact() {
    let mut state = battle();
    state
        .units
        .push(soldier(1, Side::Left, 1, 200.0, WeaponKind::Ranged, 12.0, 100.0, 0.0));
    state
        .units
        .push(soldier(2, Side::Right, 1, 500.0, WeaponKind::Ranged, 12.0, 50.0, 0.0));

    fire_projectile(&mut state, 1, 2);

    assert_eq!(state.projectiles.len(), 1);
    let proj = &state.projectiles[0];
    assert_eq!(proj.side, Side::Left);
    assert_eq!(proj.lane, 1);
    assert_eq!(proj.attacker_id, 1);
    assert_eq!(proj.start_x, 200.0);
    assert_eq!(proj.target_x, 500.0);
    assert_eq!(proj.arc_height, ARROW_ARC);
    assert!(!proj.siege);
    assert!((proj.duration - 300.0 / PROJ_SPEED).abs() < 1e-6);
    assert!(proj.duration >= 0.25);

    assert!(state.events.iter().any(|e| matches!(
        e,
        SimEvent::ProjectileFired { proj_id, side: Side::Left, lane: 1, siege: false, .. } if *proj_id == proj.id
    )));

    fly_to_impact(&mut state);

    assert!(state.projectiles.is_empty());
    assert!(
        hp_of(&state, 2) < 50.0,
        "arrow must damage the target, hp = {}",
        hp_of(&state, 2)
    );
    assert_eq!(hp_of(&state, 1), 100.0, "shooter takes no return damage");
    assert!(state
        .events
        .iter()
        .any(|e| matches!(e, SimEvent::ProjectileImpact { lane: 1, siege: false, .. })));
}

#[test]
fn test_siege_splash_adjacent_lanes() {
    let mut state = battle();
    // Attacker: Left siege engine in lane 3.
    state
        .units
        .push(soldier(10, Side::Left, 3, 100.0, WeaponKind::Siege, 65.0, 100.0, 0.0));
    // Targets: one per adjacent lane and one outside the blast radius.
    state
        .units
        .push(soldier(20, Side::Right, 2, 500.0, WeaponKind::Ranged, 5.0, 200.0, 0.0));
    state
        .units
        .push(soldier(21, Side::Right, 3, 500.0, WeaponKind::Ranged, 5.0, 200.0, 0.0));
    state
        .units
        .push(soldier(22, Side::Right, 4, 500.0, WeaponKind::Ranged, 5.0, 200.0, 0.0));
    state
        .units
        .push(soldier(23, Side::Right, 3, 700.0, WeaponKind::Ranged, 5.0, 200.0, 0.0));

    fire_projectile(&mut state, 10, 21);
    assert_eq!(state.projectiles.len(), 1);
    assert!(state.projectiles[0].siege);
    assert_eq!(state.projectiles[0].arc_height, SIEGE_ARC);

    fly_to_impact(&mut state);

    let primary = hp_of(&state, 21);
    let left_splash = hp_of(&state, 20);
    let right_splash = hp_of(&state, 22);
    let out_of_range = hp_of(&state, 23);

    assert!((primary - 135.0).abs() < 1e-3, "primary lane took {}", 200.0 - primary);
    assert!((left_splash - 167.5).abs() < 1e-3, "lane 2 took {}", 200.0 - left_splash);
    assert!((right_splash - 167.5).abs() < 1e-3, "lane 4 took {}", 200.0 - right_splash);
    assert_eq!(out_of_range, 200.0, "target outside the radius must be untouched");
    assert!(state.events.iter().any(|e| matches!(
        e,
        SimEvent::ProjectileImpact { side: Side::Left, lane: 3, siege: true, .. }
    )));
}

#[test]
fn test_projectile_pos_arc() {
    let mut proj = Projectile {
        id: 1,
        side: Side::Left,
        lane: 0,
        attacker_id: 7,
        start_x: 100.0,
        target_x: 500.0,
        t: 0.5,
        duration: 0.8,
        arc_height: 18.0,
        damage: 10.0,
        armor_piercing: false,
        knockback: 0.0,
        siege: false,
        apply_hellfire: false,
    };

    let (x, y) = proj.pos();
    assert!((x - 300.0).abs() < 1e-4, "midpoint x = {x}");
    assert!((y - (lane_y(0) - 18.0)).abs() < 1e-4, "peak y = {y}");

    proj.t = 0.0;
    let (start, start_y) = proj.pos();
    assert!((start - 100.0).abs() < 1e-4);
    assert!((start_y - lane_y(0)).abs() < 1e-4);
}

#[test]
fn test_miss_when_target_dies() {
    let mut state = battle();
    state
        .units
        .push(soldier(1, Side::Left, 4, 200.0, WeaponKind::Ranged, 12.0, 100.0, 0.0));
    state
        .units
        .push(soldier(2, Side::Right, 4, 500.0, WeaponKind::Ranged, 12.0, 50.0, 0.0));

    fire_projectile(&mut state, 1, 2);
    assert_eq!(state.projectiles.len(), 1);
    assert_eq!(state.events.len(), 1, "only the fire event so far");

    // The target is cut down by someone else mid-flight.
    for u in state.units.iter_mut().filter(|u| u.id == 2) {
        u.state = UnitAnimState::Dying;
        u.state_timer = 2.0;
    }

    fly_to_impact(&mut state);

    assert!(state.projectiles.is_empty(), "spent shot must be removed");
    assert!(
        !state.events.iter().any(|e| matches!(e, SimEvent::Hit { .. })),
        "no corpse should be struck"
    );
    assert!(
        state
            .events
            .iter()
            .any(|e| matches!(e, SimEvent::ProjectileImpact { lane: 4, .. })),
        "the shot still lands (harmlessly)"
    );
}
