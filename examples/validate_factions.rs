//! Structural validator for `assets/data/factions.ron`.
//!
//! Run with: `cargo run --example validate_factions`
//!
//! Checks the invariants this repo locks down outside the RON schema:
//! 6 factions x 6 units, slots 1..=6 in order, positive core stats, unique
//! snake_case ids, weapon -> windup/recover timing, role -> knockback, and
//! that every `bounty_gold` matches `bounty_for(breach_weight, slot)`.

use ironbanner::data::faction::{bounty_for, FactionDef, UnitRole, WeaponKind};
use std::collections::HashSet;

fn expected_knockback(role: UnitRole) -> f32 {
    match role {
        UnitRole::Skirmisher => 4.0,
        UnitRole::Infantry => 6.0,
        UnitRole::Archer => 2.0,
        UnitRole::Reach => 8.0,
        UnitRole::Cavalry => 22.0,
        UnitRole::Tank => 12.0,
        UnitRole::Behemoth => 30.0,
        UnitRole::Mage => 4.0,
        UnitRole::Siege => 18.0,
        UnitRole::Breacher => 26.0,
    }
}

fn expected_resist(role: UnitRole) -> f32 {
    match role {
        UnitRole::Tank => 0.5,
        UnitRole::Behemoth => 0.7,
        UnitRole::Breacher => 0.8,
        UnitRole::Cavalry => 0.2,
        _ => 0.0,
    }
}

fn main() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/data/factions.ron");
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"));
    let factions: Vec<FactionDef> =
        ron::from_str(&text).unwrap_or_else(|e| panic!("cannot parse {path}: {e}"));

    assert_eq!(factions.len(), 6, "expected 6 factions");

    let mut ids = HashSet::new();
    let mut unit_ids = HashSet::new();
    let mut total_units = 0usize;

    for faction in &factions {
        assert!(
            ids.insert(faction.id.clone()),
            "duplicate faction id {}",
            faction.id
        );
        assert!(!faction.name.trim().is_empty(), "{} needs a name", faction.id);
        assert!(
            !faction.tagline.trim().is_empty(),
            "{} needs a tagline",
            faction.id
        );
        assert_eq!(faction.units.len(), 6, "{} must have 6 units", faction.id);

        for (index, u) in faction.units.iter().enumerate() {
            let slot = index + 1;
            assert_eq!(u.slot, slot, "{}[{}] out of slot order", faction.id, u.id);
            assert!(
                u.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'),
                "{} unit id {} is not snake_case",
                faction.id,
                u.id
            );
            assert!(
                unit_ids.insert(u.id.clone()),
                "duplicate unit id across factions: {}",
                u.id
            );

            assert!(u.hp > 0.0, "{} {} has non-positive hp", faction.id, u.id);
            assert!(u.armor >= 0.0, "{} {} has negative armor", faction.id, u.id);
            assert!(
                u.attack > 0.0,
                "{} {} has non-positive attack",
                faction.id,
                u.id
            );
            assert!(
                u.weapon_range > 0.0,
                "{} {} has non-positive range",
                faction.id,
                u.id
            );
            assert!(u.speed > 0.0, "{} {} has non-positive speed", faction.id, u.id);
            assert!(
                u.cooldown_sec > 0.0,
                "{} {} has non-positive cooldown",
                faction.id,
                u.id
            );
            assert!(
                u.breach_weight > 0.0,
                "{} {} has non-positive breach weight",
                faction.id,
                u.id
            );

            // Locked timing conventions: Melee 0.22/0.50, Ranged 0.30/0.70, Siege 0.70/1.50.
            let (windup, recover) = match u.weapon {
                WeaponKind::Melee => (0.22, 0.50),
                WeaponKind::Ranged => (0.30, 0.70),
                WeaponKind::Siege => (0.70, 1.50),
            };
            assert!(
                (u.windup_sec - windup).abs() < 1e-6,
                "{} {} windup {} != {windup} for {:?}",
                faction.id,
                u.id,
                u.windup_sec,
                u.weapon
            );
            assert!(
                (u.recover_sec - recover).abs() < 1e-6,
                "{} {} recover {} != {recover} for {:?}",
                faction.id,
                u.id,
                u.recover_sec,
                u.weapon
            );

            assert!(
                (u.knockback - expected_knockback(u.role)).abs() < 1e-6,
                "{} {} knockback {} wrong for {:?}",
                faction.id,
                u.id,
                u.knockback,
                u.role
            );
            assert!(
                (u.knockback_resist - expected_resist(u.role)).abs() < 1e-6,
                "{} {} knockback_resist {} wrong for {:?}",
                faction.id,
                u.id,
                u.knockback_resist,
                u.role
            );

            let expected_bounty = bounty_for(u.breach_weight, u.slot);
            assert_eq!(
                u.bounty_gold, expected_bounty,
                "{} {} bounty {} != bounty_for({}, {}) = {}",
                faction.id, u.id, u.bounty_gold, u.breach_weight, u.slot, expected_bounty
            );

            // Slots 1-2 start unlocked, 3-6 must cost gold.
            if slot <= 2 {
                assert_eq!(u.unlock_gold, 0, "{} {} slot {slot} must be free", faction.id, u.id);
            } else {
                assert!(u.unlock_gold > 0, "{} {} slot {slot} must cost gold", faction.id, u.id);
            }

            total_units += 1;
        }
    }

    assert_eq!(total_units, 36, "expected 36 units total");
    assert_eq!(unit_ids.len(), 36, "expected 36 unique unit ids");

    println!("factions.ron OK: {total_units} units");
}
