//! Phase 1 integration gate: full BattleState::step orchestration — breaching,
//! win conditions, timer tie-break, and deterministic replay (SPEC §3.6).

use ironbanner::data::GameData;
use ironbanner::sim::{
    BattleConfig, BattleOutcome, BattleState, PlayerCommand, Side, SimEvent, UnitEntity,
    DT, FIELD_X_MAX, FIELD_X_MIN,
};
use std::collections::BTreeMap;
use std::path::Path;

fn game_data() -> GameData {
    GameData::load_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/data"))
        .expect("RON data must load")
}

fn config(data: &GameData, seed: u64) -> BattleConfig {
    BattleConfig {
        left_faction: data.faction("iron_crown").clone(),
        right_faction: data.faction("frostfang_clans").clone(),
        left_unlocked: [true; 6],
        right_unlocked: [true; 6],
        left_upgrades: BTreeMap::new(),
        right_upgrades: BTreeMap::new(),
        upgrades: data.upgrades.clone(),
        seed,
    }
}

/// Place a unit directly on the field (test helper).
fn place(state: &mut BattleState, side: Side, slot: usize, lane: u8, x: f32) -> u32 {
    let def = state.side(side).faction.units[slot].clone();
    let effects = state.side(side).upgrade_effects.clone();
    let id = state.alloc_id();
    let mut u = UnitEntity::from_def(&def, side, lane, id, &effects, &mut state.rng);
    u.x = x;
    state.units.push(u);
    id
}

#[test]
fn test_breach_and_victory() {
    let data = game_data();
    let mut state = BattleState::new(config(&data, 7));
    // Royal Vanguard (slot 4, breach 18) one step from the Right camp edge.
    place(&mut state, Side::Left, 4, 3, FIELD_X_MAX - 0.5);
    let events = state.step(DT, &[], &[]);
    assert!(events.iter().any(|e| matches!(e, SimEvent::Breach { side: Side::Left, weight, .. } if (*weight - 18.0).abs() < 0.01)));
    assert!((state.control - 18.0).abs() < 0.01, "control {}", state.control);
    assert!(state.units.is_empty(), "breached unit must be removed");

    // Push control to the brink, then breach again for the instant win.
    state.control = 99.0;
    place(&mut state, Side::Left, 0, 2, FIELD_X_MAX - 0.5);
    let events = state.step(DT, &[], &[]);
    assert_eq!(state.outcome, BattleOutcome::LeftWin);
    assert!(events.iter().any(|e| matches!(e, SimEvent::BattleEnded { outcome: BattleOutcome::LeftWin })));

    // Right-side breach subtracts control.
    let mut state = BattleState::new(config(&data, 7));
    place(&mut state, Side::Right, 0, 5, FIELD_X_MIN + 0.5);
    state.step(DT, &[], &[]);
    assert!(state.control < 0.0, "control {}", state.control);
}

#[test]
fn test_timer_tie_goes_to_defender() {
    let data = game_data();
    let mut state = BattleState::new(config(&data, 1));
    state.time_left = DT * 0.5;
    state.step(DT, &[], &[]);
    assert_eq!(state.outcome, BattleOutcome::RightWin, "0 control tie must go to defender");

    let mut state = BattleState::new(config(&data, 1));
    state.time_left = DT * 0.5;
    state.control = 0.5;
    state.step(DT, &[], &[]);
    assert_eq!(state.outcome, BattleOutcome::LeftWin);
}

#[test]
fn test_deterministic_replay() {
    let data = game_data();
    let script: Vec<PlayerCommand> = vec![
        PlayerCommand::Deploy,
        PlayerCommand::LaneDown,
        PlayerCommand::UnitNext,
        PlayerCommand::Deploy,
        PlayerCommand::SelectUnit(3),
        PlayerCommand::SelectLane(6),
        PlayerCommand::Deploy,
        PlayerCommand::ToggleAuto,
    ];
    let run = |seed: u64| {
        let mut state = BattleState::new(config(&data, seed));
        let mut gold_trace = Vec::new();
        for i in 0..1800 {
            let cmds = if i % 30 == 0 { script.clone() } else { Vec::new() };
            let p2 = if i % 45 == 0 { vec![PlayerCommand::Deploy, PlayerCommand::LaneUp] } else { Vec::new() };
            state.step(DT, &cmds, &p2);
            if i % 100 == 0 {
                // RNG drives y_jitter (visual spread) and colossal Charge lane
                // parity; combat math itself is deterministic. Include jitter
                // so seed divergence is observable.
                let jitter: f32 = state.units.iter().map(|u| u.y_jitter).sum();
                gold_trace.push((state.left.gold, state.right.gold, state.control, state.units.len(), jitter));
            }
        }
        (gold_trace, state.control, state.left.gold, state.right.gold, state.units.len())
    };
    assert_eq!(run(42), run(42), "same seed must replay identically");
    assert_ne!(run(42).0, run(43).0, "different seeds should diverge");
}

#[test]
fn test_full_battle_headless_no_nan() {
    let data = game_data();
    let mut state = BattleState::new(config(&data, 99));
    // Both sides auto-deploy, cycling units and lanes to flood the field.
    state.left.auto_deploy = true;
    state.right.auto_deploy = true;
    let mut steps = 0;
    while state.outcome == BattleOutcome::Ongoing && steps < 10800 {
        let p1 = if steps % 90 == 0 { vec![PlayerCommand::UnitNext, PlayerCommand::LaneDown] } else { Vec::new() };
        let p2 = if steps % 75 == 0 { vec![PlayerCommand::UnitNext, PlayerCommand::LaneUp] } else { Vec::new() };
        state.step(DT, &p1, &p2);
        steps += 1;
        for u in &state.units {
            assert!(u.x.is_finite() && u.hp.is_finite(), "NaN in unit {}", u.id);
        }
        assert!(state.control.is_finite());
    }
    assert_ne!(state.outcome, BattleOutcome::Ongoing, "battle must conclude within 180s");
    assert!(steps <= 10800);
}
