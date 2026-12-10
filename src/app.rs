//! Top-level application state machine (Menu, Faction Select, World Map,
//! War Camp, Battle, Post-Battle Summary, Campaign Victory).

use std::collections::BTreeMap;
use std::path::PathBuf;

use macroquad::prelude::*;

use crate::audio::AudioSystem;
use crate::data::{CampaignSave, GameData, GameSettings, ScreenShakeMode};
use crate::input::{p1_commands_ex, p2_commands};
use crate::render::assets::AssetStore;
use crate::render::battlefield::draw_battlefield;
use crate::render::hud::draw_hud;
use crate::render::screens::{
    draw_campaign_victory, draw_main_menu, draw_pause_overlay, draw_post_battle,
    draw_settings_screen, BattleSummary, FactionSelectScreen, MapAction, MenuAction, PauseAction,
    PostBattleAction, SettingsAction, SkirmishScreen, SkirmishSetup, WarCampAction, WarCampScreen,
    WorldMapScreen,
};
use crate::render::vfx::VfxSystem;
use crate::render::GameCamera;
use crate::sim::{
    AiController, AiDifficulty, BattleConfig, BattleOutcome, BattleState, Side, BATTLE_TIME, DT,
};

enum BattleOrigin {
    Campaign { territory_id: String, tier: u8 },
    Skirmish(SkirmishSetup),
}

struct ActiveBattle {
    state: BattleState,
    biome: String,
    ai: Option<AiController>,
    is_duel: bool,
    paused: bool,
    in_settings: bool,
    origin: BattleOrigin,
    accum: f32,
    elapsed: f32,
    p1_queue: Vec<crate::sim::PlayerCommand>,
    p2_queue: Vec<crate::sim::PlayerCommand>,
}

enum Screen {
    MainMenu,
    Settings,
    FactionSelect(FactionSelectScreen),
    Skirmish(SkirmishScreen),
    WorldMap(WorldMapScreen),
    WarCamp,
    Battle(ActiveBattle),
    PostBattle {
        summary: BattleSummary,
        origin: BattleOrigin,
        is_duel: bool,
    },
    CampaignVictory,
}

pub struct App {
    pub data: GameData,
    pub assets: AssetStore,
    pub audio: AudioSystem,
    pub vfx: VfxSystem,
    pub settings: GameSettings,
    pub settings_path: PathBuf,
    pub save: Option<CampaignSave>,
    pub save_path: PathBuf,
    screen: Screen,
    clock: f32,
    pub quit_requested: bool,
}

impl App {
    pub fn new(data: GameData, assets: AssetStore, mut audio: AudioSystem) -> Self {
        let save_path = CampaignSave::default_path();
        let save = CampaignSave::load(&save_path).unwrap_or(None);
        let settings_path = GameSettings::default_path();
        let settings = GameSettings::load(&settings_path).unwrap_or_default();
        audio.apply_settings(&settings);
        let mut vfx = VfxSystem::new();
        vfx.popups_enabled = settings.floating_popups;
        Self {
            data,
            assets,
            audio,
            vfx,
            settings,
            settings_path,
            save,
            save_path,
            screen: Screen::MainMenu,
            clock: 0.0,
            quit_requested: false,
        }
    }

    fn sync_settings(&mut self) {
        self.audio.apply_settings(&self.settings);
        self.vfx.popups_enabled = self.settings.floating_popups;
        let _ = self.settings.save_atomic(&self.settings_path);
    }

    pub fn update_and_draw(&mut self, camera: &GameCamera, dt: f32, mouse: Vec2) {
        let dt = dt.min(0.05);
        self.clock += dt;

        if is_key_pressed(KeyCode::M) {
            self.settings.sound_enabled = !self.settings.sound_enabled;
            self.sync_settings();
        }

        match &mut self.screen {
            Screen::MainMenu => {
                let has_save = self.save.as_ref().is_some_and(|s| !s.completed);
                match draw_main_menu(&self.assets, has_save, mouse) {
                    MenuAction::None => {}
                    MenuAction::ContinueCampaign => {
                        self.audio.play_sfx("ui_click", 0.5);
                        if let Some(ref save) = self.save {
                            self.screen = Screen::WorldMap(WorldMapScreen::new(save, &self.data));
                        }
                    }
                    MenuAction::Campaign => {
                        self.audio.play_sfx("ui_click", 0.5);
                        self.screen = Screen::FactionSelect(FactionSelectScreen::new());
                    }
                    MenuAction::Skirmish => {
                        self.audio.play_sfx("ui_click", 0.5);
                        self.screen = Screen::Skirmish(SkirmishScreen::new(&self.data));
                    }
                    MenuAction::Duel => {
                        self.audio.play_sfx("ui_click", 0.5);
                        self.screen = Screen::Skirmish(SkirmishScreen::new_duel(&self.data));
                    }
                    MenuAction::Settings => {
                        self.audio.play_sfx("ui_click", 0.5);
                        self.screen = Screen::Settings;
                    }
                    MenuAction::Quit => {
                        self.quit_requested = true;
                    }
                }
            }

            Screen::Settings => {
                match draw_settings_screen(&mut self.settings, mouse, false) {
                    SettingsAction::None => {}
                    SettingsAction::Changed => {
                        self.sync_settings();
                        self.audio.play_sfx("ui_click", 0.5);
                    }
                    SettingsAction::Back => {
                        self.sync_settings();
                        self.audio.play_sfx("ui_click", 0.5);
                        self.screen = Screen::MainMenu;
                    }
                }
                if is_key_pressed(KeyCode::Escape) {
                    self.sync_settings();
                    self.screen = Screen::MainMenu;
                }
            }

            Screen::FactionSelect(ref mut fs) => match fs.update(&self.data, &self.assets, mouse, self.clock) {
                Ok(Some(faction_id)) => {
                    self.audio.play_sfx("warhorn_charge", 0.5);
                    let save = CampaignSave::new_campaign(&faction_id, &self.data);
                    let _ = save.save_atomic(&self.save_path);
                    self.screen = Screen::WorldMap(WorldMapScreen::new(&save, &self.data));
                    self.save = Some(save);
                }
                Ok(None) => {}
                Err(()) => {
                    self.audio.play_sfx("ui_click", 0.5);
                    self.screen = Screen::MainMenu;
                }
            },

            Screen::Skirmish(ref mut sk) => match sk.update(&self.data, &self.assets, mouse, self.clock) {
                Ok(Some(setup)) => {
                    self.audio.play_sfx("warhorn_charge", 0.5);
                    self.start_skirmish(setup);
                }
                Ok(None) => {}
                Err(()) => {
                    self.audio.play_sfx("ui_click", 0.5);
                    self.screen = Screen::MainMenu;
                }
            },

            Screen::WorldMap(ref mut wm) => {
                let Some(ref save) = self.save else {
                    self.screen = Screen::MainMenu;
                    return;
                };
                match wm.update(save, &self.data, &self.assets, dt, mouse) {
                    MapAction::None => {}
                    MapAction::WarCamp => {
                        self.audio.play_sfx("ui_click", 0.5);
                        self.screen = Screen::WarCamp;
                    }
                    MapAction::MainMenu => {
                        self.audio.play_sfx("ui_click", 0.5);
                        self.screen = Screen::MainMenu;
                    }
                    MapAction::Attack(territory_id) => {
                        self.audio.play_sfx("warhorn_charge", 0.6);
                        self.start_campaign_battle(&territory_id);
                    }
                }
            }

            Screen::WarCamp => {
                let Some(ref mut save) = self.save else {
                    self.screen = Screen::MainMenu;
                    return;
                };
                match WarCampScreen::update(save, &self.data, &self.assets, mouse, self.clock) {
                    WarCampAction::None => {}
                    WarCampAction::Changed => {
                        self.audio.play_sfx("coin_clink", 0.6);
                        let _ = save.save_atomic(&self.save_path);
                    }
                    WarCampAction::Back => {
                        self.audio.play_sfx("ui_click", 0.5);
                        let _ = save.save_atomic(&self.save_path);
                        self.screen = Screen::WorldMap(WorldMapScreen::new(save, &self.data));
                    }
                }
            }

            Screen::Battle(ref mut b) => {
                if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P) {
                    if b.paused && b.in_settings {
                        b.in_settings = false;
                    } else {
                        b.paused = !b.paused;
                        b.in_settings = false;
                        if b.paused {
                            b.p1_queue.clear();
                            b.p2_queue.clear();
                        }
                    }
                }

                if !b.paused {
                    b.accum += dt;
                    b.elapsed += dt;
                    b.p1_queue.extend(p1_commands_ex(mouse, !b.is_duel));
                    if b.is_duel {
                        b.p2_queue.extend(p2_commands());
                    }

                    step_battle_accum(
                        &mut b.state,
                        &mut b.ai,
                        &mut b.accum,
                        &mut b.p1_queue,
                        &mut b.p2_queue,
                        &mut self.vfx,
                        &mut self.audio,
                    );
                    self.vfx.update(dt);
                }

                if self.settings.screen_shake != ScreenShakeMode::Off && !b.paused {
                    camera.set_shaken(self.vfx.shake_x, self.vfx.shake_y);
                } else {
                    camera.set_steady();
                }

                draw_battlefield(
                    &b.state,
                    &self.data,
                    &self.assets,
                    &self.vfx,
                    &b.biome,
                    b.is_duel,
                    self.settings.charge_lane_alert,
                    self.clock,
                );

                if self.settings.screen_shake != ScreenShakeMode::Full {
                    camera.set_steady();
                }

                if b.is_duel {
                    draw_hud(&b.state, Side::Left, true);
                    draw_hud(&b.state, Side::Right, true);
                } else {
                    draw_hud(&b.state, Side::Left, false);
                }

                if b.paused {
                    camera.set_steady();
                    if b.in_settings {
                        match draw_settings_screen(&mut self.settings, mouse, true) {
                            SettingsAction::None => {}
                            SettingsAction::Changed => {
                                self.audio.apply_settings(&self.settings);
                                self.vfx.popups_enabled = self.settings.floating_popups;
                                let _ = self.settings.save_atomic(&self.settings_path);
                                self.audio.play_sfx("ui_click", 0.5);
                            }
                            SettingsAction::Back => {
                                b.in_settings = false;
                                self.audio.apply_settings(&self.settings);
                                self.vfx.popups_enabled = self.settings.floating_popups;
                                let _ = self.settings.save_atomic(&self.settings_path);
                                self.audio.play_sfx("ui_click", 0.5);
                            }
                        }
                    } else {
                        match draw_pause_overlay(mouse) {
                            PauseAction::None => {}
                            PauseAction::Resume => b.paused = false,
                            PauseAction::Settings => {
                                self.audio.play_sfx("ui_click", 0.5);
                                b.in_settings = true;
                            }
                            PauseAction::QuitToMenu => {
                                self.vfx.clear();
                                self.screen = Screen::MainMenu;
                                return;
                            }
                        }
                    }
                } else if b.state.outcome != BattleOutcome::Ongoing {
                    self.finish_battle();
                }
            }

            Screen::PostBattle {
                ref summary,
                ref origin,
                is_duel,
            } => match draw_post_battle(summary, *is_duel, mouse) {
                PostBattleAction::None => {}
                PostBattleAction::Continue => {
                    self.audio.play_sfx("ui_click", 0.5);
                    if let Some(ref save) = self.save {
                        if save.completed {
                            self.screen = Screen::CampaignVictory;
                        } else {
                            self.screen = Screen::WorldMap(WorldMapScreen::new(save, &self.data));
                        }
                    } else {
                        self.screen = Screen::MainMenu;
                    }
                }
                PostBattleAction::Rematch => {
                    self.audio.play_sfx("warhorn_charge", 0.5);
                    let cloned = if let BattleOrigin::Skirmish(setup) = origin {
                        Some(setup.clone())
                    } else {
                        None
                    };
                    if let Some(setup) = cloned {
                        self.start_skirmish(setup);
                    }
                }
                PostBattleAction::MainMenu => {
                    self.audio.play_sfx("ui_click", 0.5);
                    self.screen = Screen::MainMenu;
                }
            },

            Screen::CampaignVictory => {
                if let Some(ref save) = self.save {
                    if draw_campaign_victory(save, &self.data, mouse) {
                        self.audio.play_sfx("ui_click", 0.5);
                        self.screen = Screen::MainMenu;
                    }
                } else {
                    self.screen = Screen::MainMenu;
                }
            }
        }
    }

    fn start_skirmish(&mut self, setup: SkirmishSetup) {
        self.vfx.clear();
        let mut upgrades_map = BTreeMap::new();
        for u in &self.data.upgrades {
            upgrades_map.insert(u.id.clone(), setup.upgrade_tier);
        }
        let seed = (self.clock * 1000.0) as u64 ^ 0x5A17;
        let config = BattleConfig {
            left_faction: self.data.faction(&setup.player_faction).clone(),
            right_faction: self.data.faction(&setup.enemy_faction).clone(),
            left_unlocked: [true; 6],
            right_unlocked: [true; 6],
            left_upgrades: upgrades_map.clone(),
            right_upgrades: upgrades_map,
            upgrades: self.data.upgrades.clone(),
            seed,
        };
        let ai = if setup.is_duel {
            None
        } else {
            Some(AiController::with_seed(Side::Right, setup.difficulty, seed ^ 0xBEEF))
        };
        self.screen = Screen::Battle(ActiveBattle {
            state: BattleState::new(config),
            biome: setup.biome.clone(),
            ai,
            is_duel: setup.is_duel,
            paused: false,
            in_settings: false,
            origin: BattleOrigin::Skirmish(setup),
            accum: 0.0,
            elapsed: 0.0,
            p1_queue: Vec::new(),
            p2_queue: Vec::new(),
        });
    }

    fn start_campaign_battle(&mut self, territory_id: &str) {
        let Some(ref save) = self.save else { return };
        self.vfx.clear();
        let terr = self.data.territory(territory_id).clone();
        let mut right_unlocked = [false; 6];
        for &slot in &terr.garrison_slots {
            if (1..=6).contains(&slot) {
                right_unlocked[slot - 1] = true;
            }
        }
        let mut right_upgrades = BTreeMap::new();
        for u in &self.data.upgrades {
            right_upgrades.insert(u.id.clone(), terr.upgrade_level);
        }
        let difficulty = match terr.tier {
            1 => AiDifficulty::Squire,
            2 => AiDifficulty::Warlord,
            _ => AiDifficulty::Tyrant,
        };
        let seed = (self.clock * 1000.0) as u64 ^ (save.battles_fought as u64 + 1) * 97;
        let config = BattleConfig {
            left_faction: self.data.faction(&save.faction_id).clone(),
            right_faction: self.data.faction(&terr.faction).clone(),
            left_unlocked: save.unlocked_array(),
            right_unlocked,
            left_upgrades: save.upgrades.clone(),
            right_upgrades,
            upgrades: self.data.upgrades.clone(),
            seed,
        };
        self.screen = Screen::Battle(ActiveBattle {
            state: BattleState::new(config),
            biome: terr.biome,
            ai: Some(AiController::with_seed(Side::Right, difficulty, seed ^ 0xCAFE)),
            is_duel: false,
            paused: false,
            in_settings: false,
            origin: BattleOrigin::Campaign {
                territory_id: terr.id,
                tier: terr.tier,
            },
            accum: 0.0,
            elapsed: 0.0,
            p1_queue: Vec::new(),
            p2_queue: Vec::new(),
        });
    }

    fn finish_battle(&mut self) {
        self.vfx.clear();
        let Screen::Battle(b) = std::mem::replace(&mut self.screen, Screen::MainMenu) else {
            return;
        };
        let won = b.state.outcome == BattleOutcome::LeftWin;
        let duration_sec = (BATTLE_TIME - b.state.time_left).max(0.0);
        let kill_gold = b.state.left.gold;

        let (is_campaign, territory_name, capture_bonus, speed_bonus) = match &b.origin {
            BattleOrigin::Campaign { territory_id, tier } => {
                let tname = self.data.territory(territory_id).name.clone();
                let cap = if won { 180 + (*tier as u32) * 140 } else { 0 };
                let spd = if won && duration_sec < 120.0 {
                    ((120.0 - duration_sec) * 1.5).round() as u32
                } else {
                    0
                };
                if let Some(ref mut save) = self.save {
                    let earned = kill_gold + cap + spd;
                    save.gold += earned;
                    save.gold_earned_total += earned;
                    save.battles_fought += 1;
                    if won {
                        save.battles_won += 1;
                        if !save.is_owned(territory_id) {
                            save.owned.push(territory_id.clone());
                        }
                        if save.owned.len() >= 18 {
                            save.completed = true;
                        }
                    }
                    save.units_slain += b.state.left.kills;
                    save.playtime_seconds += b.elapsed.round() as u64;
                    let _ = save.save_atomic(&self.save_path);
                }
                (true, Some(tname), cap, spd)
            }
            BattleOrigin::Skirmish(_) => (false, None, 0, 0),
        };

        let summary = BattleSummary {
            outcome: b.state.outcome,
            is_campaign,
            territory_name,
            left_name: b.state.left.faction.name,
            right_name: b.state.right.faction.name,
            final_control: b.state.control,
            duration_sec,
            kills: b.state.left.kills,
            losses: b.state.left.losses,
            kill_gold,
            capture_bonus,
            speed_bonus,
        };
        self.screen = Screen::PostBattle {
            summary,
            origin: b.origin,
            is_duel: b.is_duel,
        };
    }
}

fn step_battle_accum(
    state: &mut BattleState,
    ai: &mut Option<AiController>,
    accum: &mut f32,
    p1_queue: &mut Vec<crate::sim::PlayerCommand>,
    p2_queue: &mut Vec<crate::sim::PlayerCommand>,
    vfx: &mut VfxSystem,
    audio: &mut AudioSystem,
) {
    while *accum >= DT && state.outcome == BattleOutcome::Ongoing {
        *accum -= DT;
        let p1_step = std::mem::take(p1_queue);
        let p2_step = if let Some(ref mut ai) = ai {
            ai.update(state, DT)
        } else {
            std::mem::take(p2_queue)
        };
        let events = state.step(DT, &p1_step, &p2_step);
        vfx.ingest(&events);
        audio.play_events(&events, DT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::PlayerCommand;
    use std::path::Path;

    #[test]
    fn queued_inputs_survive_120hz_sub_dt_frames() {
        let data = GameData::load_from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/data"))
            .expect("RON data must load");
        let mut state = BattleState::new(BattleConfig {
            left_faction: data.faction("iron_crown").clone(),
            right_faction: data.faction("frostfang_clans").clone(),
            left_unlocked: [true; 6],
            right_unlocked: [true; 6],
            left_upgrades: BTreeMap::new(),
            right_upgrades: BTreeMap::new(),
            upgrades: data.upgrades.clone(),
            seed: 1,
        });
        let mut ai = None;
        let mut accum = 0.0f32;
        let mut p1_queue = Vec::new();
        let mut p2_queue = Vec::new();
        let mut vfx = VfxSystem::new();
        let mut audio = AudioSystem::empty_for_test();

        // Frame 1 at 120 Hz (dt < DT): input is queued, sim does not step yet.
        accum += 1.0 / 120.0;
        p1_queue.push(PlayerCommand::LaneUp);
        p1_queue.push(PlayerCommand::Deploy);
        step_battle_accum(&mut state, &mut ai, &mut accum, &mut p1_queue, &mut p2_queue, &mut vfx, &mut audio);
        assert_eq!(state.left.selected_lane, 3, "sim has not stepped yet");
        assert_eq!(p1_queue.len(), 2, "queued commands must not be dropped");

        // Frame 2 at 120 Hz: accum >= DT, queued commands execute.
        accum += 1.0 / 120.0;
        step_battle_accum(&mut state, &mut ai, &mut accum, &mut p1_queue, &mut p2_queue, &mut vfx, &mut audio);
        assert_eq!(state.left.selected_lane, 2);
        assert_eq!(state.units.len(), 1);
        assert!(p1_queue.is_empty());
    }
}
