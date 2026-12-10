//! Event-driven SFX player consuming `SimEvent` (SPEC §7.2).

use macroquad::audio::{load_sound, play_sound, PlaySoundParams, Sound};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use crate::data::GameSettings;
use crate::sim::{SimEvent, TraitPulseKind};

const SFX_FILES: &[(&str, &str)] = &[
    ("sword_hit", "assets/audio/sword_hit.wav"),
    ("bow_shot", "assets/audio/bow_shot.wav"),
    ("heavy_hit", "assets/audio/heavy_hit.wav"),
    ("siege_boom", "assets/audio/siege_boom.wav"),
    ("warhorn_charge", "assets/audio/warhorn_charge.wav"),
    ("breach_horn", "assets/audio/breach_horn.wav"),
    ("coin_clink", "assets/audio/coin_clink.wav"),
    ("ui_click", "assets/audio/ui_click.wav"),
];

pub const SFX_COUNT: usize = SFX_FILES.len();

pub struct AudioSystem {
    sounds: HashMap<&'static str, Sound>,
    pub muted: bool,
    pub master_volume: f32,
    cooldowns: HashMap<&'static str, f32>,
}

impl AudioSystem {
    pub async fn load() -> Self {
        Self::load_counted(Arc::new(AtomicUsize::new(0))).await
    }

    pub async fn load_counted(done: Arc<AtomicUsize>) -> Self {
        let mut sounds = HashMap::new();
        for &(key, path) in SFX_FILES {
            if let Ok(sound) = load_sound(path).await {
                sounds.insert(key, sound);
            }
            done.fetch_add(1, Ordering::Relaxed);
        }
        Self {
            sounds,
            muted: false,
            master_volume: 1.0,
            cooldowns: HashMap::new(),
        }
    }

    pub fn empty_for_test() -> Self {
        Self {
            sounds: HashMap::new(),
            muted: true,
            master_volume: 1.0,
            cooldowns: HashMap::new(),
        }
    }

    pub fn apply_settings(&mut self, settings: &GameSettings) {
        self.muted = !settings.sound_enabled;
        self.master_volume = (settings.volume_percent as f32 / 100.0).clamp(0.0, 1.0);
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
    }

    pub fn play_sfx(&mut self, key: &'static str, volume: f32) {
        if self.muted || self.master_volume <= 0.0 {
            return;
        }
        if self.cooldowns.get(key).copied().unwrap_or(0.0) > 0.0 {
            return;
        }
        if let Some(sound) = self.sounds.get(key) {
            play_sound(
                sound,
                PlaySoundParams {
                    looped: false,
                    volume: (volume * self.master_volume).clamp(0.0, 1.0),
                },
            );
            self.cooldowns.insert(key, 0.07);
        }
    }

    pub fn play_events(&mut self, events: &[SimEvent], dt: f32) {
        for cd in self.cooldowns.values_mut() {
            *cd = (*cd - dt).max(0.0);
        }
        for ev in events {
            match *ev {
                SimEvent::Hit { melee, damage, .. } => {
                    if melee {
                        if damage >= 35.0 {
                            self.play_sfx("heavy_hit", 0.45);
                        } else {
                            self.play_sfx("sword_hit", 0.32);
                        }
                    }
                }
                SimEvent::ProjectileFired { siege, .. } => {
                    if !siege {
                        self.play_sfx("bow_shot", 0.25);
                    }
                }
                SimEvent::ProjectileImpact { siege, .. } => {
                    if siege {
                        self.play_sfx("siege_boom", 0.60);
                    }
                }
                SimEvent::ChargeActivated { .. } => {
                    self.play_sfx("warhorn_charge", 0.70);
                }
                SimEvent::Breach { .. } => {
                    self.play_sfx("breach_horn", 0.65);
                }
                SimEvent::BattleEnded { .. } => {
                    self.play_sfx("warhorn_charge", 0.55);
                }
                SimEvent::TraitPulse { kind, .. } => match kind {
                    TraitPulseKind::SeismicStomp => self.play_sfx("heavy_hit", 0.50),
                    TraitPulseKind::HellfireBlast => self.play_sfx("siege_boom", 0.45),
                    TraitPulseKind::NecroticRaise | TraitPulseKind::BloodlustKill => {}
                },
                SimEvent::Spawn { .. } | SimEvent::Kill { .. } => {}
            }
        }
    }
}
