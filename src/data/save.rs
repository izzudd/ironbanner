//! Persistent campaign progress (SPEC §5). Atomic JSON save/load.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[cfg(not(target_arch = "wasm32"))]
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::{GameData, TerritoryDef};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CampaignSave {
    pub faction_id: String,
    pub gold: u32,
    /// Territory ids currently owned by the player.
    pub owned: Vec<String>,
    /// Unlocked unit slots, 1-based (starts [1, 2]).
    pub unlocked_slots: Vec<usize>,
    /// upgrade id -> level 0..=10.
    pub upgrades: BTreeMap<String, u8>,
    pub battles_fought: u32,
    pub battles_won: u32,
    pub units_slain: u32,
    pub gold_earned_total: u32,
    pub playtime_seconds: u64,
    pub completed: bool,
}

impl CampaignSave {
    /// ~/Library/Application Support/ironbanner/save.json on macOS;
    /// $HOME/.local/share/ironbanner/save.json elsewhere;
    /// `"ironbanner_save"` localStorage key on wasm32.
    pub fn default_path() -> PathBuf {
        #[cfg(target_arch = "wasm32")]
        {
            return PathBuf::from("ironbanner_save");
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(home) = std::env::var_os("HOME") else {
                return PathBuf::from("ironbanner_save.json");
            };
            let home = PathBuf::from(home);
            #[cfg(target_os = "macos")]
            {
                home.join("Library/Application Support/ironbanner/save.json")
            }
            #[cfg(not(target_os = "macos"))]
            {
                home.join(".local/share/ironbanner/save.json")
            }
        }
    }

    /// Load; Ok(None) when the file (or localStorage key) does not exist.
    pub fn load(path: &Path) -> Result<Option<Self>, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let key = path.to_string_lossy();
            return match crate::data::web_storage::get_item(&key) {
                Some(text) => serde_json::from_str(&text)
                    .map(Some)
                    .map_err(|e| format!("cannot parse {key}: {e}")),
                None => Ok(None),
            };
        }
        #[cfg(not(target_arch = "wasm32"))]
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)
                .map(Some)
                .map_err(|e| format!("cannot parse {}: {e}", path.display())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("cannot read {}: {e}", path.display())),
        }
    }

    /// Write via tmp file + rename (or localStorage on wasm32) so a crash never corrupts progress.
    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            let json = serde_json::to_string_pretty(self)
                .map_err(|e| format!("cannot serialize save: {e}"))?;
            let key = path.to_string_lossy();
            return crate::data::web_storage::set_item(&key, &json);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(parent) = path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
                }
            }
            let json = serde_json::to_string_pretty(self)
                .map_err(|e| format!("cannot serialize save: {e}"))?;
            let tmp = path.with_extension("json.tmp");
            std::fs::write(&tmp, json)
                .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
            std::fs::rename(&tmp, path)
                .map_err(|e| format!("cannot rename {} -> {}: {e}", tmp.display(), path.display()))
        }
    }

    /// Create a fresh campaign starting at the chosen faction's tier-1 borderland.
    pub fn new_campaign(faction_id: &str, data: &GameData) -> Self {
        let home_territory = data
            .campaign
            .territories
            .iter()
            .find(|t| t.faction == faction_id && t.tier == 1)
            .or_else(|| {
                data.campaign
                    .territories
                    .iter()
                    .find(|t| t.faction == faction_id)
            })
            .expect("faction must own at least one territory");

        let mut upgrades = BTreeMap::new();
        for u in &data.upgrades {
            upgrades.insert(u.id.clone(), 0);
        }

        Self {
            faction_id: faction_id.to_owned(),
            gold: 0,
            owned: vec![home_territory.id.clone()],
            unlocked_slots: vec![1, 2],
            upgrades,
            battles_fought: 0,
            battles_won: 0,
            units_slain: 0,
            gold_earned_total: 0,
            playtime_seconds: 0,
            completed: false,
        }
    }

    pub fn unlocked_array(&self) -> [bool; 6] {
        let mut arr = [false; 6];
        for &slot in &self.unlocked_slots {
            if (1..=6).contains(&slot) {
                arr[slot - 1] = true;
            }
        }
        arr
    }

    pub fn is_owned(&self, territory_id: &str) -> bool {
        self.owned.iter().any(|id| id == territory_id)
    }

    pub fn upgrade_level(&self, upgrade_id: &str) -> u8 {
        self.upgrades.get(upgrade_id).copied().unwrap_or(0)
    }

    pub fn attackable_territories<'a>(&self, data: &'a GameData) -> Vec<&'a TerritoryDef> {
        data.campaign
            .territories
            .iter()
            .filter(|t| {
                !self.is_owned(&t.id) && t.neighbors.iter().any(|n| self.is_owned(n))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_data() -> GameData {
        GameData::load_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/data"))
            .expect("RON data must load")
    }

    #[test]
    fn test_load_missing() {
        let missing = std::env::temp_dir().join("ironbanner_nonexistent_save_12345.json");
        let _ = std::fs::remove_file(&missing);
        assert_eq!(CampaignSave::load(&missing).unwrap(), None);
    }

    #[test]
    fn test_save_roundtrip() {
        let data = load_data();
        let mut save = CampaignSave::new_campaign("iron_crown", &data);
        save.gold = 640;
        save.battles_fought = 3;
        save.battles_won = 2;
        save.unlocked_slots.push(3);
        save.upgrades.insert("weapon_mastery".to_owned(), 2);

        let dir = std::env::temp_dir().join("ironbanner_test_save");
        let path = dir.join("save.json");
        let _ = std::fs::remove_dir_all(&dir);

        save.save_atomic(&path).expect("save_atomic must succeed");
        let loaded = CampaignSave::load(&path)
            .expect("load must succeed")
            .expect("save must exist");
        assert_eq!(save, loaded);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_new_campaign_has_attackable_neighbors() {
        let data = load_data();
        for f in &data.factions {
            let save = CampaignSave::new_campaign(&f.id, &data);
            assert_eq!(save.owned.len(), 1);
            assert_eq!(save.unlocked_array(), [true, true, false, false, false, false]);
            let targets = save.attackable_territories(&data);
            assert!(!targets.is_empty(), "faction {} must have attackable neighbors", f.id);
        }
    }
}
