//! Live battlefield entities. Pure data + state machine — no engine imports.

use crate::data::{UnitDef, UnitRole, UpgradeDef, WeaponKind};
use rand::Rng;
use std::collections::BTreeMap;

use super::{Side, CHARGE_KNOCKBACK_MULT, CHARGE_SPEED_MULT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitAnimState {
    Marching,
    Windup,
    Recovering,
    Dying,
}

/// One spawned soldier. Stats are already upgrade-adjusted at spawn time.
#[derive(Debug, Clone)]
pub struct UnitEntity {
    pub id: u32,
    pub side: Side,
    pub lane: u8,
    /// 0-based index into the faction's unit list.
    pub slot: usize,
    pub role: UnitRole,
    pub weapon: WeaponKind,
    pub x: f32,
    /// Small per-unit vertical offset (±4px) so stacks stay readable.
    pub y_jitter: f32,
    pub hp: f32,
    pub max_hp: f32,
    pub attack: f32,
    pub armor: f32,
    pub armor_piercing: bool,
    pub speed: f32,
    pub weapon_range: f32,
    pub knockback: f32,
    pub knockback_resist: f32,
    pub breach_weight: f32,
    pub bounty_gold: u32,
    pub windup_sec: f32,
    pub recover_sec: f32,
    pub state: UnitAnimState,
    /// Counts down in Windup/Recovering; counts the 2s death fade in Dying.
    pub state_timer: f32,
    pub target_id: Option<u32>,
    /// Remaining Charge-wave buff time (speed +35%, knockback +40%).
    pub charge_buff_timer: f32,
    /// White hit-flash countdown for rendering (0.08s on damage).
    pub hit_flash: f32,
    /// Verdant Wardens: first strike deals +45% damage.
    pub first_strike_ready: bool,
    /// Frostfang Clans: 0..=3 stacks (+14% atk speed, +12% move speed per stack).
    pub bloodlust_stacks: u8,
    /// Cragborn Host: counts melee strikes landed to trigger Seismic Stomp every 3rd hit.
    pub melee_hits_landed: u8,
    /// Cinderborn Pact: remaining Hellfire burn duration (seconds).
    pub burn_timer: f32,
    /// Cinderborn Pact: armor-ignoring Hellfire DPS.
    pub burn_dps: f32,
    /// Side that applied the active Hellfire burn.
    pub burn_source_side: Option<Side>,
    /// Iron Crown: true while within 65px of a same-lane ally.
    pub shield_wall_active: bool,
    /// Ashen Covenant: true when raised on the field by Necrotic Tide.
    pub raised: bool,
}

impl UnitEntity {
    /// Spawn from a definition, applying accumulated upgrade effects.
    pub fn from_def(
        def: &UnitDef,
        side: Side,
        lane: u8,
        id: u32,
        effects: &BTreeMap<String, f32>,
        rng: &mut impl Rng,
    ) -> Self {
        let get = |k: &str, d: f32| *effects.get(k).unwrap_or(&d);
        let hp = def.hp * get("hp_mult", 1.0);
        Self {
            id,
            side,
            lane,
            slot: def.slot - 1,
            role: def.role,
            weapon: def.weapon,
            x: side.spawn_x(),
            y_jitter: rng.gen_range(-4.0..4.0),
            hp,
            max_hp: hp,
            attack: def.attack * get("attack_mult", 1.0),
            armor: def.armor + get("armor_add", 0.0),
            armor_piercing: def.armor_piercing,
            speed: def.speed * get("speed_mult", 1.0),
            weapon_range: def.weapon_range,
            knockback: def.knockback,
            knockback_resist: def.knockback_resist,
            breach_weight: def.breach_weight,
            bounty_gold: def.bounty_gold,
            windup_sec: def.windup_sec,
            recover_sec: def.recover_sec,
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

    pub fn is_alive(&self) -> bool {
        self.state != UnitAnimState::Dying
    }

    pub fn speed_mult(&self) -> f32 {
        let charge = if self.charge_buff_timer > 0.0 { CHARGE_SPEED_MULT } else { 1.0 };
        let fury = 1.0 + 0.08 * self.bloodlust_stacks as f32;
        charge * fury
    }

    pub fn attack_cadence_mult(&self) -> f32 {
        1.0 + 0.09 * self.bloodlust_stacks as f32
    }

    pub fn knockback_mult(&self) -> f32 {
        if self.charge_buff_timer > 0.0 { CHARGE_KNOCKBACK_MULT } else { 1.0 }
    }

    /// Render-space y (lane center + jitter).
    pub fn y(&self, lane_center: f32) -> f32 {
        lane_center + self.y_jitter
    }
}

/// Fold per-level upgrade effects into one accumulator. Keys ending in `_add`
/// sum; all other keys (the `*_mult` family) multiply. Defaults: mults 1.0,
/// `armor_add` 0.0. Levels are 1-based; level N applies levels 1..=N.
pub fn accumulate_effects(
    upgrades: &[UpgradeDef],
    levels: &BTreeMap<String, u8>,
) -> BTreeMap<String, f32> {
    let mut out: BTreeMap<String, f32> = BTreeMap::new();
    for def in upgrades {
        let lvl = levels.get(&def.id).copied().unwrap_or(0) as usize;
        for level in def.levels.iter().take(lvl.min(def.levels.len())) {
            for (key, value) in &level.effects {
                let entry = out.entry(key.clone()).or_insert(if key.ends_with("_add") { 0.0 } else { 1.0 });
                if key.ends_with("_add") {
                    *entry += value;
                } else {
                    *entry *= value;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::GameData;
    use std::path::Path;

    #[test]
    fn test_accumulate_effects_lv10_and_clamping() {
        let data = GameData::load_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/data"))
            .expect("RON data must load");

        let mut lv10 = BTreeMap::new();
        let mut lv15 = BTreeMap::new();
        for u in &data.upgrades {
            lv10.insert(u.id.clone(), 10);
            lv15.insert(u.id.clone(), 15);
        }

        let effects = accumulate_effects(&data.upgrades, &lv10);
        let approx = |actual: f32, expected: f32| {
            assert!(
                (actual - expected).abs() < 1e-4,
                "expected {expected}, got {actual}"
            );
        };

        approx(effects["attack_mult"], 1.12_f32.powi(10));
        approx(effects["hp_mult"], 1.15_f32.powi(10));
        approx(effects["armor_add"], 5.0);
        approx(effects["speed_mult"], 1.08_f32.powi(10));
        assert!(effects["cooldown_mult"] > 0.0);
        approx(effects["cooldown_mult"], 0.91_f32.powi(10));
        approx(effects["charge_gain_mult"], 1.18_f32.powi(10));

        let clamped = accumulate_effects(&data.upgrades, &lv15);
        assert_eq!(effects, clamped);
    }
}
