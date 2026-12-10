//! Combat system integration tests (SPEC §3.5). Factions are built in code so
//! these tests never depend on the RON content files.

use ironbanner::data::{FactionDef, UnitDef, UnitRole, WeaponKind};
use ironbanner::sim::{
    combat, BattleConfig, BattleState, Side, SimEvent, UnitAnimState, UnitEntity, CHARGE_PER_KILL,
    CHARGE_PER_LOSS, DT,
};
use rand::rngs::SmallRng;
use rand::SeedableRng;
use std::collections::BTreeMap;

fn unit_def(slot: usize, weapon: WeaponKind) -> UnitDef {
    UnitDef {
        id: format!("u{slot}"),
        name: format!("Unit {slot}"),
        slot,
        role: UnitRole::Infantry,
        weapon,
        hp: 100.0,
        armor: 0.0,
        attack: 10.0,
        armor_piercing: false,
        weapon_range: 26.0,
        speed: 60.0,
        cooldown_sec: 2.0,
        breach_weight: 5.0,
        bounty_gold: 4,
        unlock_gold: 0,
        windup_sec: 0.2,
        recover_sec: 0.5,
        knockback: 0.0,
        knockback_resist: 0.0,
    }
}

fn faction(id: &str) -> FactionDef {
    FactionDef {
        id: id.to_string(),
        name: id.to_string(),
        tagline: String::new(),
        color: [12, 34, 56],
        accent: [78, 90, 12],
        units: (1..=6).map(|slot| unit_def(slot, WeaponKind::Melee)).collect(),
    }
}

fn battle() -> BattleState {
    BattleState::new(BattleConfig {
        left_faction: faction("left"),
        right_faction: faction("right"),
        left_unlocked: [true; 6],
        right_unlocked: [true; 6],
        left_upgrades: BTreeMap::new(),
        right_upgrades: BTreeMap::new(),
        upgrades: Vec::new(),
        seed: 7,
    })
}

fn spawn(state: &mut BattleState, def: &UnitDef, side: Side, lane: u8, x: f32) -> u32 {
    let id = state.alloc_id();
    let mut rng = SmallRng::seed_from_u64(u64::from(id));
    let effects: BTreeMap<String, f32> = BTreeMap::new();
    let mut unit = UnitEntity::from_def(def, side, lane, id, &effects, &mut rng);
    unit.x = x;
    unit.y_jitter = 0.0;
    state.units.push(unit);
    id
}

fn find(state: &BattleState, id: u32) -> &UnitEntity {
    state
        .units
        .iter()
        .find(|u| u.id == id)
        .expect("unit must still exist")
}

#[test]
fn test_armor_formula() {
    assert!((combat::armor_mitigation(6.0, false) - 0.48).abs() < 1e-5);
    assert!((combat::armor_mitigation(10.0, false) - 0.65).abs() < 1e-5);
    assert!((combat::armor_mitigation(100.0, false) - 0.65).abs() < 1e-5);
    assert!((combat::armor_mitigation(6.0, true) - 0.192).abs() < 1e-5);
    assert!((combat::armor_mitigation(0.0, false)).abs() < 1e-6);

    assert!((combat::effective_damage(42.0, 6.0, false) - 42.0 * 0.52).abs() < 1e-4);
    // Huge armor cannot push damage below the floor of 1.
    assert!((combat::effective_damage(1.0, 100.0, false) - 1.0).abs() < 1e-6);
}

#[test]
fn test_knockback_shoves_backward() {
    let mut state = battle();

    let mut def = unit_def(1, WeaponKind::Melee);
    def.hp = 200.0;
    let target = spawn(&mut state, &def, Side::Right, 3, 600.0);
    combat::damage_unit(&mut state, 1, Side::Left, target, 10.0, false, 22.0, true);

    let hit = find(&state, target);
    assert!((hit.x - 622.0).abs() < 1e-3, "knockback x = {}", hit.x);
    assert!((hit.hp - 190.0).abs() < 1e-3);

    let event = state
        .events
        .iter()
        .rev()
        .find(|e| matches!(e, SimEvent::Hit { target_id, .. } if *target_id == target))
        .expect("a Hit event must be emitted");
    match event {
        SimEvent::Hit { damage, x, lane, side, melee, .. } => {
            assert!((*damage - 10.0).abs() < 1e-4, "damage = {damage}");
            assert!((*x - 622.0).abs() < 1e-3, "event x = {x}");
            assert_eq!(*lane, 3);
            assert_eq!(*side, Side::Left);
            assert!(*melee);
        }
        _ => unreachable!(),
    }

    // Half resistance halves the shove.
    let mut cushioned = unit_def(1, WeaponKind::Melee);
    cushioned.hp = 200.0;
    cushioned.knockback_resist = 0.5;
    let target = spawn(&mut state, &cushioned, Side::Right, 4, 600.0);
    combat::damage_unit(&mut state, 1, Side::Left, target, 10.0, false, 22.0, true);
    let hit = find(&state, target);
    assert!((hit.x - 611.0).abs() < 1e-3, "resisted x = {}", hit.x);
}

#[test]
fn test_kill_bounty_and_charge() {
    let mut state = battle();

    let mut def = unit_def(1, WeaponKind::Melee);
    def.hp = 1.0;
    def.bounty_gold = 7;
    let victim = spawn(&mut state, &def, Side::Right, 5, 700.0);
    let gold_before = state.left.gold;

    combat::damage_unit(&mut state, 2, Side::Left, victim, 10.0, false, 0.0, true);

    let corpse = find(&state, victim);
    assert_eq!(corpse.state, UnitAnimState::Dying);
    assert!((corpse.state_timer - 2.0).abs() < 1e-6);
    assert!(corpse.target_id.is_none());

    assert_eq!(state.left.gold, gold_before + 7);
    assert_eq!(state.left.kills, 1);
    assert_eq!(state.right.losses, 1);

    let kill = state
        .events
        .iter()
        .find(|e| matches!(e, SimEvent::Kill { unit_id, .. } if *unit_id == victim))
        .expect("a Kill event must be emitted");
    match kill {
        SimEvent::Kill { bounty, killer_side, side, lane, .. } => {
            assert_eq!(*bounty, 7);
            assert_eq!(*killer_side, Side::Left);
            assert_eq!(*side, Side::Right);
            assert_eq!(*lane, 5);
        }
        _ => unreachable!(),
    }

    assert!((state.left.charge - CHARGE_PER_KILL).abs() < 1e-4, "killer charge = {}", state.left.charge);
    assert!((state.right.charge - CHARGE_PER_LOSS).abs() < 1e-4, "victim charge = {}", state.right.charge);
}

#[test]
fn test_pike_reach_stacking() {
    let mut state = battle();

    let mut tank_def = unit_def(1, WeaponKind::Melee);
    tank_def.hp = 300.0;
    tank_def.attack = 40.0;
    tank_def.weapon_range = 26.0;
    tank_def.speed = 62.0;
    tank_def.windup_sec = 1.0;
    let tank = spawn(&mut state, &tank_def, Side::Left, 3, 500.0);

    let mut halberd_def = unit_def(3, WeaponKind::Melee);
    halberd_def.hp = 95.0;
    halberd_def.attack = 22.0;
    halberd_def.weapon_range = 68.0;
    halberd_def.speed = 0.0;
    halberd_def.windup_sec = 0.15;
    let halberdier = spawn(&mut state, &halberd_def, Side::Left, 3, 460.0);

    let mut enemy_def = unit_def(1, WeaponKind::Melee);
    enemy_def.hp = 500.0;
    enemy_def.attack = 14.0;
    enemy_def.weapon_range = 26.0;
    enemy_def.speed = 62.0;
    let enemy = spawn(&mut state, &enemy_def, Side::Right, 3, 528.0);
    // Pin the enemy in place so only reach decides who lands the first blow.
    state.units.iter_mut().find(|u| u.id == enemy).expect("enemy").speed = 0.0;

    // Both friendlies stand in the same lane with no collision between them.
    assert!((find(&state, halberdier).x - 460.0).abs() < f32::EPSILON);

    let mut hp_loss = 0.0;
    for _ in 0..30 {
        let before = find(&state, enemy).hp;
        combat::step_combat(&mut state, DT);
        let after = find(&state, enemy).hp;
        if after < before {
            hp_loss += before - after;
        }
    }

    // Only the halberdier reached: exactly one 22-damage swing in 0.5s.
    assert!(hp_loss > 0.0, "the halberdier must connect through the tank");
    assert!((hp_loss - 22.0).abs() < 1e-3, "enemy hp loss = {hp_loss}");
    assert!((find(&state, enemy).hp - 478.0).abs() < 1e-3);

    // The tank closed the gap, then stopped just short of the enemy; its 1s
    // windup has not landed yet (hp loss is purely the halberdier's).
    let tank = find(&state, tank);
    assert!(tank.x > 501.0, "tank should advance, x = {}", tank.x);
    assert!(tank.x < 504.0, "tank should stop at its own reach, x = {}", tank.x);
    assert!(matches!(tank.state, UnitAnimState::Marching | UnitAnimState::Windup));
}

#[test]
fn test_melee_duel_resolves() {
    let mut state = battle();

    let mut def = unit_def(1, WeaponKind::Melee);
    def.attack = 14.0;
    def.hp = 85.0;
    def.windup_sec = 0.22;
    def.recover_sec = 0.5;
    def.speed = 62.0;
    def.weapon_range = 26.0;
    def.knockback = 6.0;
    let left = spawn(&mut state, &def, Side::Left, 2, 590.0);
    let right = spawn(&mut state, &def, Side::Right, 2, 630.0);

    let mut resolved = false;
    for _ in 0..60 * 30 {
        combat::step_combat(&mut state, DT);
        for unit in &state.units {
            assert!(unit.x.is_finite(), "x went non-finite");
            assert!(unit.hp.is_finite(), "hp went non-finite");
        }
        if state.units.iter().any(|u| u.state == UnitAnimState::Dying) || state.units.len() < 2 {
            resolved = true;
            break;
        }
    }

    assert!(resolved, "the duel must resolve within 30 seconds");
    assert!(state.units.iter().any(|u| u.id == left || u.id == right));
    assert!(state.left.gold > 0 || state.right.gold > 0, "the killer banks a bounty");
}
