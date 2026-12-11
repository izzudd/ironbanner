pub mod campaign;
pub mod faction;
pub mod save;
pub mod settings;
#[cfg(target_arch = "wasm32")]
pub mod web_storage;

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

pub use campaign::{CampaignGraph, TerritoryDef};
pub use faction::{FactionDef, FactionTrait, UnitDef, UnitRole, WeaponKind};
pub use save::CampaignSave;
pub use settings::{GameSettings, ScreenShakeMode};

/// One level of one War Camp upgrade. `effects` maps effect-key -> value, e.g.
/// `attack_mult: 1.12`, `hp_mult: 1.15`, `armor_add: 0.5`, `speed_mult: 1.08`,
/// `cooldown_mult: 0.91`, `charge_gain_mult: 1.18`.
#[derive(Debug, Clone, Deserialize)]
pub struct UpgradeLevel {
    pub cost_gold: u32,
    pub effects: BTreeMap<String, f32>,
}

/// Maximum upgrade level purchasable by the player (War Camp & Skirmish).
pub const MAX_UPGRADE_LEVEL: usize = 10;

#[derive(Debug, Clone, Deserialize)]
pub struct UpgradeDef {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Exactly 10 entries, index 0 = level 1.
    pub levels: Vec<UpgradeLevel>,
}

/// Everything the game needs, loaded and validated from `assets/data/*.ron`.
#[derive(Debug, Clone)]
pub struct GameData {
    pub factions: Vec<FactionDef>,
    pub upgrades: Vec<UpgradeDef>,
    pub campaign: CampaignGraph,
}

impl GameData {
    /// Read the three RON files under `dir` (the repo's `assets/data`).
    pub fn load_from_dir(dir: &Path) -> Result<Self, String> {
        let factions: Vec<FactionDef> = read_ron(&dir.join("factions.ron"))?;
        let upgrades: Vec<UpgradeDef> = read_ron(&dir.join("upgrades.ron"))?;
        let campaign: CampaignGraph = read_ron(&dir.join("campaign.ron"))?;
        let data = Self { factions, upgrades, campaign };
        data.validate()?;
        Ok(data)
    }

    /// Parse the three RON data files embedded directly in the binary (for WASM).
    pub fn load_embedded() -> Result<Self, String> {
        let factions: Vec<FactionDef> = ron::from_str(include_str!("../../assets/data/factions.ron"))
            .map_err(|e| format!("cannot parse embedded factions.ron: {e}"))?;
        let upgrades: Vec<UpgradeDef> = ron::from_str(include_str!("../../assets/data/upgrades.ron"))
            .map_err(|e| format!("cannot parse embedded upgrades.ron: {e}"))?;
        let campaign: CampaignGraph = ron::from_str(include_str!("../../assets/data/campaign.ron"))
            .map_err(|e| format!("cannot parse embedded campaign.ron: {e}"))?;
        let data = Self { factions, upgrades, campaign };
        data.validate()?;
        Ok(data)
    }

    pub fn faction(&self, id: &str) -> &FactionDef {
        self.factions
            .iter()
            .find(|f| f.id == id)
            .unwrap_or_else(|| panic!("unknown faction id {id}"))
    }

    pub fn territory(&self, id: &str) -> &TerritoryDef {
        self.campaign
            .territories
            .iter()
            .find(|t| t.id == id)
            .unwrap_or_else(|| panic!("unknown territory id {id}"))
    }

    pub fn upgrade(&self, id: &str) -> &UpgradeDef {
        self.upgrades
            .iter()
            .find(|u| u.id == id)
            .unwrap_or_else(|| panic!("unknown upgrade id {id}"))
    }

    /// Structural checks required by PLAN.md §3.4.
    pub fn validate(&self) -> Result<(), String> {
        if self.factions.len() != 6 {
            return Err(format!("expected 6 factions, got {}", self.factions.len()));
        }
        for f in &self.factions {
            if f.units.len() != 6 {
                return Err(format!("faction {} must have exactly 6 units", f.id));
            }
            for (i, u) in f.units.iter().enumerate() {
                if u.slot != i + 1 {
                    return Err(format!("faction {} unit slots must be 1..6 in order", f.id));
                }
                if u.hp <= 0.0 || u.attack <= 0.0 || u.cooldown_sec <= 0.0 || u.speed <= 0.0 {
                    return Err(format!("faction {} unit {} has non-positive core stat", f.id, u.id));
                }
                if u.weapon_range <= 0.0 || u.breach_weight <= 0.0 {
                    return Err(format!("faction {} unit {} has invalid range/breach", f.id, u.id));
                }
            }
        }
        if self.upgrades.len() != 5 {
            return Err(format!("expected 5 upgrades, got {}", self.upgrades.len()));
        }
        for u in &self.upgrades {
            if u.levels.len() != MAX_UPGRADE_LEVEL {
                return Err(format!(
                    "upgrade {} must have exactly {} levels",
                    u.id, MAX_UPGRADE_LEVEL
                ));
            }
            for lv in &u.levels {
                if lv.cost_gold == 0 {
                    return Err(format!("upgrade {} has zero-cost level", u.id));
                }
            }
        }
        let terrs = &self.campaign.territories;
        if terrs.len() != 18 {
            return Err(format!("expected 18 territories, got {}", terrs.len()));
        }
        for t in terrs {
            if self.factions.iter().all(|f| f.id != t.faction) {
                return Err(format!("territory {} references unknown faction {}", t.id, t.faction));
            }
            for n in &t.neighbors {
                let other = terrs.iter().find(|o| &o.id == n);
                match other {
                    None => return Err(format!("territory {} neighbor {n} does not exist", t.id)),
                    Some(o) if !o.neighbors.iter().any(|x| x == &t.id) => {
                        return Err(format!("adjacency {} -> {n} is not bidirectional", t.id));
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
}

fn read_ron<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    ron::from_str(&text).map_err(|e| format!("cannot parse {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/data")
    }

    #[test]
    fn test_data_integrity() {
        let data = GameData::load_from_dir(&data_dir()).expect("RON data must load and validate");
        assert_eq!(data.factions.len(), 6);
        assert_eq!(data.factions.iter().map(|f| f.units.len()).sum::<usize>(), 36);
        assert_eq!(data.upgrades.len(), 5);
        for u in &data.upgrades {
            assert_eq!(u.levels.len(), MAX_UPGRADE_LEVEL);
        }
        assert_eq!(data.campaign.territories.len(), 18);
        assert!(data.campaign.territories.iter().all(|t| t.upgrade_level <= 4));
        assert_eq!(
            data.campaign
                .territories
                .iter()
                .map(|t| t.upgrade_level)
                .max(),
            Some(4)
        );
        GameData::load_embedded().expect("embedded RON data must load and validate");
    }
}
