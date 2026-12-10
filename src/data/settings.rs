//! Persistent user preferences (audio, volume, screen shake, popups, alerts).

use serde::{Deserialize, Serialize};
#[cfg(not(target_arch = "wasm32"))]
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScreenShakeMode {
    Full,
    BattlefieldOnly,
    Off,
}

impl ScreenShakeMode {
    pub fn label(self) -> &'static str {
        match self {
            ScreenShakeMode::Full => "Full",
            ScreenShakeMode::BattlefieldOnly => "Battlefield Only",
            ScreenShakeMode::Off => "Off",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            ScreenShakeMode::Full => "Battlefield and HUD shake on heavy impacts",
            ScreenShakeMode::BattlefieldOnly => "Battlefield shakes; HUD stays steady",
            ScreenShakeMode::Off => "Disable all camera shake",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct GameSettings {
    pub sound_enabled: bool,
    pub volume_percent: u8,
    pub screen_shake: ScreenShakeMode,
    pub floating_popups: bool,
    pub charge_lane_alert: bool,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            sound_enabled: true,
            volume_percent: 100,
            screen_shake: ScreenShakeMode::BattlefieldOnly,
            floating_popups: true,
            charge_lane_alert: true,
        }
    }
}

impl GameSettings {
    /// ~/Library/Application Support/ironbanner/settings.json on macOS;
    /// $HOME/.local/share/ironbanner/settings.json elsewhere;
    /// `"ironbanner_settings"` localStorage key on wasm32.
    pub fn default_path() -> PathBuf {
        #[cfg(target_arch = "wasm32")]
        {
            return PathBuf::from("ironbanner_settings");
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(home) = std::env::var_os("HOME") else {
                return PathBuf::from("ironbanner_settings.json");
            };
            let home = PathBuf::from(home);
            #[cfg(target_os = "macos")]
            {
                home.join("Library/Application Support/ironbanner/settings.json")
            }
            #[cfg(not(target_os = "macos"))]
            {
                home.join(".local/share/ironbanner/settings.json")
            }
        }
    }

    /// Load settings; returns `Default::default()` when the file/key does not exist.
    pub fn load(path: &Path) -> Result<Self, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let key = path.to_string_lossy();
            return match crate::data::web_storage::get_item(&key) {
                Some(text) => serde_json::from_str(&text)
                    .map_err(|e| format!("cannot parse {key}: {e}")),
                None => Ok(Self::default()),
            };
        }
        #[cfg(not(target_arch = "wasm32"))]
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| format!("cannot parse {}: {e}", path.display())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("cannot read {}: {e}", path.display())),
        }
    }

    /// Write via tmp file + rename (or localStorage on wasm32) so a crash never corrupts settings.
    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        #[cfg(target_arch = "wasm32")]
        {
            let json = serde_json::to_string_pretty(self)
                .map_err(|e| format!("cannot serialize settings: {e}"))?;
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
                .map_err(|e| format!("cannot serialize settings: {e}"))?;
            let tmp = path.with_extension("json.tmp");
            std::fs::write(&tmp, json)
                .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
            std::fs::rename(&tmp, path)
                .map_err(|e| format!("cannot rename {} -> {}: {e}", tmp.display(), path.display()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_settings_missing_returns_default() {
        let missing = std::env::temp_dir().join("ironbanner_missing_settings_98765.json");
        let _ = std::fs::remove_file(&missing);
        let loaded = GameSettings::load(&missing).expect("missing file should yield default");
        assert_eq!(loaded, GameSettings::default());
    }

    #[test]
    fn test_settings_roundtrip() {
        let settings = GameSettings {
            sound_enabled: false,
            volume_percent: 50,
            screen_shake: ScreenShakeMode::Off,
            floating_popups: false,
            charge_lane_alert: false,
        };
        let dir = std::env::temp_dir().join("ironbanner_test_settings");
        let path = dir.join("settings.json");
        let _ = std::fs::remove_dir_all(&dir);

        settings.save_atomic(&path).expect("save_atomic must succeed");
        let loaded = GameSettings::load(&path).expect("load must succeed");
        assert_eq!(settings, loaded);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
