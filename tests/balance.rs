use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use ironbanner::data::GameData;
use ironbanner::sim::{
    AiController, AiDifficulty, BattleConfig, BattleOutcome, BattleState, PlayerCommand, Side, DT,
};

fn load_data() -> GameData {
    GameData::load_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/data"))
        .expect("RON data must load")
}

#[test]
fn test_stress_200_units() {
    let data = load_data();
    let mut state = BattleState::new(BattleConfig {
        left_faction: data.faction("iron_crown").clone(),
        right_faction: data.faction("frostfang_clans").clone(),
        left_unlocked: [true; 6],
        right_unlocked: [true; 6],
        left_upgrades: BTreeMap::new(),
        right_upgrades: BTreeMap::new(),
        upgrades: data.upgrades.clone(),
        seed: 99,
    });

    // Spawn 208 units across all 8 lanes (13 waves x 8 lanes x 2 sides).
    for wave in 0..13 {
        let slot = wave % 6;
        for lane in 0..8u8 {
            state.left.cooldowns = [0.0; 6];
            state.left.global_cadence = 0.0;
            state.right.cooldowns = [0.0; 6];
            state.right.global_cadence = 0.0;
            state.step(
                DT,
                &[
                    PlayerCommand::SelectLane(lane),
                    PlayerCommand::SelectUnit(slot),
                    PlayerCommand::Deploy,
                ],
                &[
                    PlayerCommand::SelectLane(lane),
                    PlayerCommand::SelectUnit(slot),
                    PlayerCommand::Deploy,
                ],
            );
        }
    }
    assert!(
        state.units.len() >= 200,
        "expected >= 200 units, got {}",
        state.units.len()
    );

    let start = Instant::now();
    for _ in 0..600 {
        state.step(DT, &[], &[]);
        for u in &state.units {
            assert!(u.x.is_finite() && u.hp.is_finite());
        }
    }
    let elapsed = start.elapsed();
    assert!(
        elapsed.as_secs_f32() < 2.0,
        "600 ticks with 200+ units took {:?} (expected < 2.0s)",
        elapsed
    );
}

#[test]
fn test_faction_balance_matrix() {
    let data = load_data();
    let ids: Vec<String> = data.factions.iter().map(|f| f.id.clone()).collect();
    let mut wins: BTreeMap<String, u32> = BTreeMap::new();
    let mut games: BTreeMap<String, u32> = BTreeMap::new();
    for id in &ids {
        wins.insert(id.clone(), 0);
        games.insert(id.clone(), 0);
    }

    for (i, left_id) in ids.iter().enumerate() {
        for (j, right_id) in ids.iter().enumerate() {
            if i == j {
                continue;
            }
            for seed_idx in 0..2u64 {
                let seed = (i as u64) * 100 + (j as u64) * 10 + seed_idx + 1;
                let mut state = BattleState::new(BattleConfig {
                    left_faction: data.faction(left_id).clone(),
                    right_faction: data.faction(right_id).clone(),
                    left_unlocked: [true; 6],
                    right_unlocked: [true; 6],
                    left_upgrades: BTreeMap::new(),
                    right_upgrades: BTreeMap::new(),
                    upgrades: data.upgrades.clone(),
                    seed,
                });
                let mut left_ai = AiController::with_seed(Side::Left, AiDifficulty::Tyrant, seed ^ 0x1111);
                let mut right_ai = AiController::with_seed(Side::Right, AiDifficulty::Tyrant, seed ^ 0x2222);

                for _ in 0..12_000 {
                    let p1 = left_ai.update(&state, DT);
                    let p2 = right_ai.update(&state, DT);
                    state.step(DT, &p1, &p2);
                    if state.outcome != BattleOutcome::Ongoing {
                        break;
                    }
                }
                *games.get_mut(left_id).unwrap() += 1;
                *games.get_mut(right_id).unwrap() += 1;
                match state.outcome {
                    BattleOutcome::LeftWin => *wins.get_mut(left_id).unwrap() += 1,
                    BattleOutcome::RightWin => *wins.get_mut(right_id).unwrap() += 1,
                    BattleOutcome::Ongoing => panic!("match {left_id} vs {right_id} did not finish"),
                }
            }
        }
    }

    let mut out_of_band = Vec::new();
    for id in &ids {
        let w = wins[id];
        let g = games[id];
        let rate = w as f32 / g as f32;
        println!("Faction {id:<18}: {w}/{g} ({:.1}%)", rate * 100.0);
        if !(0.30..=0.70).contains(&rate) {
            out_of_band.push(format!("{id}: {:.1}%", rate * 100.0));
        }
    }
    assert!(
        out_of_band.is_empty(),
        "factions outside 30%..=70% balance band: {:?}",
        out_of_band
    );
}
