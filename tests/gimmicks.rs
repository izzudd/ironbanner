use std::collections::BTreeMap;
use std::path::Path;

use ironbanner::data::GameData;
use ironbanner::sim::{
    BattleConfig, BattleState, PlayerCommand, Side, SimEvent, TraitPulseKind, DT,
};

fn load_data() -> GameData {
    GameData::load_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/data"))
        .expect("RON data must load")
}

fn new_battle(data: &GameData, left: &str, right: &str) -> BattleState {
    BattleState::new(BattleConfig {
        left_faction: data.faction(left).clone(),
        right_faction: data.faction(right).clone(),
        left_unlocked: [true; 6],
        right_unlocked: [true; 6],
        left_upgrades: BTreeMap::new(),
        right_upgrades: BTreeMap::new(),
        upgrades: data.upgrades.clone(),
        seed: 77,
    })
}

#[test]
fn test_iron_crown_shield_wall() {
    let data = load_data();
    let mut state = new_battle(&data, "iron_crown", "frostfang_clans");
    state.step(DT, &[PlayerCommand::SelectUnit(0), PlayerCommand::Deploy], &[]);
    assert_eq!(state.units.len(), 1);
    assert!(!state.units[0].shield_wall_active);

    // Second Iron Crown unit in the same lane within 65px activates Shield Wall for both.
    state.left.cooldowns = [0.0; 6];
    state.left.global_cadence = 0.0;
    state.step(DT, &[PlayerCommand::SelectUnit(0), PlayerCommand::Deploy], &[]);
    assert_eq!(state.units.len(), 2);
    assert!(state.units[0].shield_wall_active);
    assert!(state.units[1].shield_wall_active);
}

#[test]
fn test_verdant_wardens_ambush_volley() {
    let data = load_data();
    let mut state = new_battle(&data, "verdant_wardens", "iron_crown");
    state.step(DT, &[PlayerCommand::SelectUnit(0), PlayerCommand::Deploy], &[]);
    assert!(state.units[0].first_strike_ready);

    // Spawn an enemy right in front of the Briar Runner.
    state.step(
        DT,
        &[],
        &[PlayerCommand::SelectUnit(0), PlayerCommand::Deploy],
    );
    state.units[0].x = 600.0;
    state.units[1].x = 615.0;

    let mut first_hit_dmg = None;
    for _ in 0..40 {
        let events = state.step(DT, &[], &[]);
        for ev in events {
            if let SimEvent::Hit { side: Side::Left, damage, .. } = ev {
                first_hit_dmg = Some(damage);
                break;
            }
        }
        if first_hit_dmg.is_some() {
            break;
        }
    }
    let dmg = first_hit_dmg.expect("verdant unit should land first strike");
    // Base Briar Runner atk=15 * 1.45 = 21.75 before Iron Crown armor (16%): ~18.27
    assert!(dmg > 16.0, "expected +45% ambush first strike, got {dmg}");
    assert!(!state.units[0].first_strike_ready);
}

#[test]
fn test_frostfang_bloodlust() {
    let data = load_data();
    let mut state = new_battle(&data, "frostfang_clans", "iron_crown");
    state.step(
        DT,
        &[PlayerCommand::SelectUnit(0), PlayerCommand::Deploy],
        &[PlayerCommand::SelectUnit(0), PlayerCommand::Deploy],
    );
    state.units[0].x = 600.0;
    state.units[0].hp = state.units[0].max_hp * 0.5;
    state.units[1].x = 615.0;
    state.units[1].hp = 5.0;

    let mut saw_pulse = false;
    for _ in 0..30 {
        let events = state.step(DT, &[], &[]);
        if events.iter().any(|e| {
            matches!(
                e,
                SimEvent::TraitPulse {
                    kind: TraitPulseKind::BloodlustKill,
                    ..
                }
            )
        }) {
            saw_pulse = true;
            break;
        }
    }
    assert!(saw_pulse, "BloodlustKill pulse should fire on kill");
    assert_eq!(state.units[0].bloodlust_stacks, 1);
    assert!(state.units[0].hp > state.units[0].max_hp * 0.5, "killer must heal 15% HP");
}

#[test]
fn test_cragborn_seismic_stomp() {
    let data = load_data();
    let mut state = new_battle(&data, "cragborn_host", "iron_crown");
    // Deploy Maul-Bearer (slot 1, melee) vs 2 Iron Crown footmen
    state.step(
        DT,
        &[PlayerCommand::SelectUnit(1), PlayerCommand::Deploy],
        &[PlayerCommand::SelectUnit(0), PlayerCommand::Deploy],
    );
    state.right.cooldowns = [0.0; 6];
    state.right.global_cadence = 0.0;
    state.step(DT, &[], &[PlayerCommand::SelectUnit(0), PlayerCommand::Deploy]);

    state.units[0].x = 600.0;
    state.units[0].hp = 999.0;
    state.units[1].x = 618.0;
    state.units[1].hp = 500.0;
    state.units[2].x = 625.0;
    state.units[2].hp = 500.0;

    let mut saw_stomp = false;
    for _ in 0..240 {
        let events = state.step(DT, &[], &[]);
        if events.iter().any(|e| {
            matches!(
                e,
                SimEvent::TraitPulse {
                    kind: TraitPulseKind::SeismicStomp,
                    ..
                }
            )
        }) {
            saw_stomp = true;
            break;
        }
    }
    assert!(saw_stomp, "SeismicStomp should trigger on 3rd melee hit");
    assert!(state.units[2].hp < 500.0, "secondary enemy in 55px must take stomp AoE");
}

#[test]
fn test_ashen_covenant_necrotic_tide() {
    let data = load_data();
    let mut state = new_battle(&data, "ashen_covenant", "iron_crown");
    // Deploy 1 Dread Knight (slot 3) vs 3 low-HP Iron Crown footmen.
    state.step(
        DT,
        &[PlayerCommand::SelectUnit(3), PlayerCommand::Deploy],
        &[PlayerCommand::SelectUnit(0), PlayerCommand::Deploy],
    );
    for _ in 0..2 {
        state.right.cooldowns = [0.0; 6];
        state.right.global_cadence = 0.0;
        state.step(DT, &[], &[PlayerCommand::SelectUnit(0), PlayerCommand::Deploy]);
    }
    state.units[0].x = 600.0;
    state.units[0].hp = 999.0;
    for u in &mut state.units[1..4] {
        u.x = 618.0;
        u.hp = 5.0;
    }

    let mut saw_raise = false;
    for _ in 0..240 {
        let events = state.step(DT, &[], &[]);
        if events.iter().any(|e| {
            matches!(
                e,
                SimEvent::TraitPulse {
                    kind: TraitPulseKind::NecroticRaise,
                    ..
                }
            )
        }) {
            saw_raise = true;
            break;
        }
    }
    assert!(saw_raise, "NecroticRaise should fire on 3rd enemy slain");
    assert!(
        state.units.iter().any(|u| u.side == Side::Left && u.raised),
        "a raised thrall must exist on the battlefield"
    );
}

#[test]
fn test_cinderborn_hellfire_detonation() {
    let data = load_data();
    let mut state = new_battle(&data, "cinderborn_pact", "iron_crown");
    state.step(
        DT,
        &[PlayerCommand::SelectUnit(0), PlayerCommand::Deploy],
        &[PlayerCommand::SelectUnit(0), PlayerCommand::Deploy],
    );
    state.right.cooldowns = [0.0; 6];
    state.right.global_cadence = 0.0;
    state.step(DT, &[], &[PlayerCommand::SelectUnit(0), PlayerCommand::Deploy]);

    state.units[0].x = 600.0;
    state.units[0].hp = 999.0;
    state.units[1].x = 615.0;
    state.units[1].hp = 18.0; // dies in 2 hits after Hellfire applied on hit 1
    state.units[2].x = 630.0; // bystander within 50px
    state.units[2].hp = 200.0;

    let mut saw_blast = false;
    for _ in 0..180 {
        let events = state.step(DT, &[], &[]);
        if events.iter().any(|e| {
            matches!(
                e,
                SimEvent::TraitPulse {
                    kind: TraitPulseKind::HellfireBlast,
                    ..
                }
            )
        }) {
            saw_blast = true;
            break;
        }
    }
    assert!(saw_blast, "HellfireBlast should trigger when a burning enemy dies");
    assert!(
        state.units[2].hp < 200.0,
        "bystander enemy within 50px must take explosion damage"
    );
}
