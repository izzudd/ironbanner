use std::collections::BTreeMap;
use std::path::Path;

use ironbanner::data::GameData;
use ironbanner::sim::{
    AiController, AiDifficulty, BattleConfig, BattleOutcome, BattleState, Side, SimEvent, DT,
};

fn load_data() -> GameData {
    GameData::load_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/data"))
        .expect("RON data must load")
}

fn run_ai_match(
    data: &GameData,
    left_faction: &str,
    right_faction: &str,
    left_diff: AiDifficulty,
    right_diff: AiDifficulty,
    unlocked: [bool; 6],
    seed: u64,
) -> (BattleState, bool) {
    let mut state = BattleState::new(BattleConfig {
        left_faction: data.faction(left_faction).clone(),
        right_faction: data.faction(right_faction).clone(),
        left_unlocked: unlocked,
        right_unlocked: unlocked,
        left_upgrades: BTreeMap::new(),
        right_upgrades: BTreeMap::new(),
        upgrades: data.upgrades.clone(),
        seed,
    });
    let mut left_ai = AiController::with_seed(Side::Left, left_diff, seed ^ 0xA11CE);
    let mut right_ai = AiController::with_seed(Side::Right, right_diff, seed ^ 0xB0B0);
    let mut saw_charge = false;

    for _ in 0..12_000 {
        let p1 = left_ai.update(&state, DT);
        let p2 = right_ai.update(&state, DT);
        let events = state.step(DT, &p1, &p2);
        for ev in &events {
            if matches!(ev, SimEvent::ChargeActivated { .. }) {
                saw_charge = true;
            }
        }
        for u in &state.units {
            assert!(u.x.is_finite(), "unit x became non-finite");
            assert!(u.hp.is_finite(), "unit hp became non-finite");
        }
        assert!(state.control.is_finite(), "control became non-finite");
        if state.outcome != BattleOutcome::Ongoing {
            break;
        }
    }
    (state, saw_charge)
}

#[test]
fn test_ai_vs_ai() {
    let data = load_data();
    let (state, saw_charge) = run_ai_match(
        &data,
        "iron_crown",
        "frostfang_clans",
        AiDifficulty::Warlord,
        AiDifficulty::Warlord,
        [true; 6],
        42,
    );
    assert_ne!(state.outcome, BattleOutcome::Ongoing, "battle must finish");
    assert!(state.left.kills > 0, "left should record kills");
    assert!(state.right.kills > 0, "right should record kills");
    assert!(saw_charge, "ChargeActivated should fire at least once");
}

#[test]
fn test_ai_tyrant_beats_squire() {
    let data = load_data();
    let mut tyrant_wins = 0;
    for i in 0..6u64 {
        let (state, _) = run_ai_match(
            &data,
            "iron_crown",
            "iron_crown",
            AiDifficulty::Tyrant,
            AiDifficulty::Squire,
            [true; 6],
            100 + i * 7,
        );
        if state.outcome == BattleOutcome::LeftWin {
            tyrant_wins += 1;
        }
    }
    assert!(
        tyrant_wins >= 5,
        "Tyrant should beat Squire in >= 5/6 mirrored matches, got {tyrant_wins}/6"
    );
}

#[test]
fn test_ai_only_deploys_unlocked() {
    let data = load_data();
    let mut state = BattleState::new(BattleConfig {
        left_faction: data.faction("iron_crown").clone(),
        right_faction: data.faction("frostfang_clans").clone(),
        left_unlocked: [true, true, false, false, false, false],
        right_unlocked: [true, true, false, false, false, false],
        left_upgrades: BTreeMap::new(),
        right_upgrades: BTreeMap::new(),
        upgrades: data.upgrades.clone(),
        seed: 7,
    });
    let mut left_ai = AiController::new(Side::Left, AiDifficulty::Tyrant);
    let mut right_ai = AiController::new(Side::Right, AiDifficulty::Tyrant);

    for _ in 0..1800 {
        let p1 = left_ai.update(&state, DT);
        let p2 = right_ai.update(&state, DT);
        let events = state.step(DT, &p1, &p2);
        for ev in events {
            if let SimEvent::Spawn { slot, .. } = ev {
                assert!(slot < 2, "AI spawned locked slot {slot}");
            }
        }
        if state.outcome != BattleOutcome::Ongoing {
            break;
        }
    }
}
