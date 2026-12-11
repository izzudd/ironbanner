//! Menu, Skirmish/Duel setup, Campaign Faction Select, World Map, War Camp,
//! Post-Battle Summary, Campaign Victory Chronicle, and Pause overlay.

use macroquad::prelude::*;

use crate::data::{
    CampaignSave, FactionDef, GameData, GameSettings, ScreenShakeMode, TerritoryDef, UnitDef,
    UnitRole, MAX_UPGRADE_LEVEL,
};
use crate::sim::{AiDifficulty, BattleOutcome, UnitAnimState, VIEW_H, VIEW_W};

use super::assets::{draw_unit_sprite_or_fallback, AssetStore};
use super::text::{draw_text_bold, draw_text_crisp, measure_text_bold, measure_text_crisp};
use super::{faction_text_color, rgb, CRIMSON, FOREST_TEXT, GOLD, GOLD_TEXT, SEPIA, VELLUM};

const BIOMES: [(&str, &str); 6] = [
    ("sunlit_causeway", "Sunlit Causeway"),
    ("whispering_canopy", "Whispering Canopy"),
    ("frostbite_gorge", "Frostbite Gorge"),
    ("basalt_bridge", "Basalt Bridge"),
    ("marrowfen_marsh", "Marrowfen Marsh"),
    ("obsidian_gate", "Obsidian Gate"),
];

// ── Shared parchment UI primitives ───────────────────────────────────────────

fn ink(a: f32) -> Color {
    Color::new(SEPIA.r, SEPIA.g, SEPIA.b, a)
}

fn gold(a: f32) -> Color {
    Color::new(GOLD.r, GOLD.g, GOLD.b, a)
}

fn vellum(a: f32) -> Color {
    Color::new(VELLUM.r, VELLUM.g, VELLUM.b, a)
}

fn center_text(text: &str, cx: f32, baseline: f32, size: f32, col: Color) {
    let w = measure_text_crisp(text, size).width;
    draw_text_crisp(text, cx - w * 0.5, baseline, size, col);
}

fn center_bold(text: &str, cx: f32, baseline: f32, size: f32, col: Color) {
    let w = measure_text_bold(text, size).width;
    draw_text_bold(text, cx - w * 0.5, baseline, size, col);
}

fn parchment_box(x: f32, y: f32, w: f32, h: f32) {
    draw_rectangle(x + 3.0, y + 4.0, w, h, ink(0.28));
    draw_rectangle(x, y, w, h, vellum(0.95));
    draw_rectangle_lines(x, y, w, h, 2.0, ink(0.85));
    draw_rectangle_lines(x + 4.0, y + 4.0, w - 8.0, h - 8.0, 1.0, gold(0.6));
}

fn ui_button(rect: Rect, label: &str, mouse: Vec2, enabled: bool, primary: bool) -> bool {
    let hovered = enabled && rect.contains(mouse);
    let bg = if !enabled {
        Color::new(0.84, 0.79, 0.70, 0.95)
    } else if primary {
        if hovered { CRIMSON } else { Color::new(0.40, 0.11, 0.09, 0.95) }
    } else if hovered {
        gold(0.35)
    } else {
        vellum(0.96)
    };
    let border = if hovered { GOLD } else { ink(0.85) };
    let text_col = if !enabled {
        ink(0.75)
    } else if primary {
        VELLUM
    } else {
        SEPIA
    };

    draw_rectangle(rect.x + 2.0, rect.y + 3.0, rect.w, rect.h, ink(0.22));
    draw_rectangle(rect.x, rect.y, rect.w, rect.h, bg);
    draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, if hovered { 2.5 } else { 1.5 }, border);
    center_bold(label, rect.x + rect.w * 0.5, rect.y + rect.h * 0.62, 18.0, text_col);

    hovered && is_mouse_button_pressed(MouseButton::Left)
}

fn cycle_row(x: f32, y: f32, w: f32, label: &str, value: &str, mouse: Vec2) -> i32 {
    draw_text_crisp(label, x, y + 24.0, 18.0, SEPIA);
    let left_btn = Rect::new(x + 190.0, y, 36.0, 34.0);
    let right_btn = Rect::new(x + w - 36.0, y, 36.0, 34.0);
    let val_rect = Rect::new(x + 232.0, y, w - 274.0, 34.0);

    draw_rectangle(val_rect.x, val_rect.y, val_rect.w, val_rect.h, vellum(0.98));
    draw_rectangle_lines(val_rect.x, val_rect.y, val_rect.w, val_rect.h, 1.2, ink(0.6));
    center_text(value, val_rect.x + val_rect.w * 0.5, val_rect.y + 23.0, 18.0, SEPIA);

    let mut delta = 0;
    if ui_button(left_btn, "<", mouse, true, false) {
        delta = -1;
    }
    if ui_button(right_btn, ">", mouse, true, false) {
        delta = 1;
    }
    delta
}

fn wrap_index(len: usize, cur: usize, delta: i32) -> usize {
    if len == 0 {
        return 0;
    }
    ((cur as isize + delta as isize).rem_euclid(len as isize)) as usize
}

fn preview_scale(role: UnitRole, has_sprite: bool) -> f32 {
    if has_sprite {
        match role {
            UnitRole::Behemoth | UnitRole::Siege => 1.02,
            UnitRole::Breacher => 1.08,
            _ => 1.15,
        }
    } else {
        match role {
            UnitRole::Behemoth | UnitRole::Siege => 0.88,
            UnitRole::Breacher => 0.98,
            UnitRole::Cavalry | UnitRole::Tank => 1.15,
            _ => 1.32,
        }
    }
}

fn role_label(role: UnitRole) -> &'static str {
    match role {
        UnitRole::Infantry => "Infantry",
        UnitRole::Skirmisher => "Skirmisher",
        UnitRole::Archer => "Archer",
        UnitRole::Reach => "Reach",
        UnitRole::Cavalry => "Cavalry",
        UnitRole::Tank => "Heavy Tank",
        UnitRole::Behemoth => "Behemoth",
        UnitRole::Mage => "Mage",
        UnitRole::Siege => "Siege",
        UnitRole::Breacher => "Breacher",
    }
}

fn draw_unit_preview(
    assets: &AssetStore,
    unit: &UnitDef,
    fac: &FactionDef,
    cx: f32,
    feet_y: f32,
    facing: f32,
    time: f32,
    phase_offset: f32,
    alpha: f32,
) {
    let slot = unit.slot.saturating_sub(1);
    let scale = preview_scale(unit.role, assets.has_unit_art(&fac.id, slot));
    draw_ellipse(
        cx,
        feet_y + 2.0,
        12.0 * scale,
        3.5 * scale,
        0.0,
        Color::new(0.10, 0.08, 0.06, 0.25 * alpha),
    );
    let cycle = (time + phase_offset * 0.43).rem_euclid(2.8);
    let (anim_state, walk_phase, lunge) = if cycle < 1.95 {
        (UnitAnimState::Marching, time * 8.5 + phase_offset, 0.0)
    } else if cycle < 2.30 {
        (UnitAnimState::Windup, 0.0, (cycle - 1.95) / 0.35)
    } else {
        (UnitAnimState::Recovering, 0.0, 1.0 - (cycle - 2.30) / 0.50)
    };
    draw_unit_sprite_or_fallback(
        assets,
        &fac.id,
        slot,
        unit.role,
        unit.weapon,
        rgb(fac.color),
        rgb(fac.accent),
        cx,
        feet_y,
        facing,
        scale,
        anim_state,
        false,
        walk_phase,
        lunge,
        0.0,
        alpha,
    );
}

// ── Main Menu ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub enum MenuAction {
    None,
    ContinueCampaign,
    Campaign,
    Skirmish,
    Duel,
    Settings,
    Quit,
}

pub fn draw_main_menu(assets: &AssetStore, has_save: bool, mouse: Vec2) -> MenuAction {
    if let Some(tex) = assets.get("ui:title") {
        draw_texture_ex(
            tex,
            0.0,
            0.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(VIEW_W, VIEW_H)),
                ..Default::default()
            },
        );
        draw_rectangle(0.0, 0.0, VIEW_W, VIEW_H, Color::new(0.10, 0.07, 0.05, 0.36));
    } else {
        draw_rectangle(0.0, 0.0, VIEW_W, VIEW_H, VELLUM);
    }

    // Title crest
    parchment_box(330.0, 44.0, 620.0, 124.0);
    center_bold("IRONBANNER", VIEW_W * 0.5, 102.0, 48.0, CRIMSON);
    center_bold("CALL TO WAR", VIEW_W * 0.5, 138.0, 22.0, SEPIA);

    // Button stack
    let bx = VIEW_W * 0.5 - 165.0;
    let bw = 330.0;
    let bh = 42.0;
    let mut y = if has_save { 214.0 } else { 240.0 };
    let gap = 50.0;

    if has_save {
        if ui_button(Rect::new(bx, y, bw, bh), "CONTINUE CAMPAIGN", mouse, true, true) {
            return MenuAction::ContinueCampaign;
        }
        y += gap;
    }
    if ui_button(
        Rect::new(bx, y, bw, bh),
        if has_save { "NEW CAMPAIGN" } else { "CONQUEST CAMPAIGN" },
        mouse,
        true,
        !has_save,
    ) {
        return MenuAction::Campaign;
    }
    y += gap;
    if ui_button(Rect::new(bx, y, bw, bh), "QUICK SKIRMISH", mouse, true, false) {
        return MenuAction::Skirmish;
    }
    y += gap;
    if ui_button(Rect::new(bx, y, bw, bh), "LOCAL 2-PLAYER DUEL", mouse, true, false) {
        return MenuAction::Duel;
    }
    y += gap;
    if ui_button(Rect::new(bx, y, bw, bh), "SETTINGS", mouse, true, false) {
        return MenuAction::Settings;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        y += gap;
        if ui_button(Rect::new(bx, y, bw, bh), "QUIT", mouse, true, false) {
            return MenuAction::Quit;
        }
    }

    parchment_box(160.0, 646.0, 960.0, 44.0);
    center_text(
        "P1: W/S or Up/Down Lane  |  A/D or Left/Right Unit  |  Space/Enter Deploy  |  Q Charge!  |  Tab Auto  |  M Mute",
        VIEW_W * 0.5,
        674.0,
        15.0,
        SEPIA,
    );

    MenuAction::None
}

// ── Quick Skirmish & Local 2P Duel Setup ─────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct SkirmishSetup {
    pub player_faction: String,
    pub enemy_faction: String,
    pub biome: String,
    pub difficulty: AiDifficulty,
    pub upgrade_tier: u8,
    pub is_duel: bool,
}

#[derive(Debug, Clone)]
pub struct SkirmishScreen {
    pub setup: SkirmishSetup,
}

impl SkirmishScreen {
    pub fn new(data: &GameData) -> Self {
        Self::new_with_mode(data, false)
    }

    pub fn new_duel(data: &GameData) -> Self {
        Self::new_with_mode(data, true)
    }

    fn new_with_mode(data: &GameData, is_duel: bool) -> Self {
        let p1 = data.factions.first().map(|f| f.id.clone()).unwrap_or_default();
        let p2 = data.factions.get(2).or_else(|| data.factions.get(1)).map(|f| f.id.clone()).unwrap_or_else(|| p1.clone());
        Self {
            setup: SkirmishSetup {
                player_faction: p1,
                enemy_faction: p2,
                biome: BIOMES[0].0.to_owned(),
                difficulty: AiDifficulty::Warlord,
                upgrade_tier: 2,
                is_duel,
            },
        }
    }

    pub fn update(&mut self, data: &GameData, assets: &AssetStore, mouse: Vec2, time: f32) -> Result<Option<SkirmishSetup>, ()> {
        draw_rectangle(0.0, 0.0, VIEW_W, VIEW_H, VELLUM);
        parchment_box(90.0, 40.0, 1100.0, 640.0);

        let title = if self.setup.is_duel {
            "LOCAL 2-PLAYER DUEL SETUP"
        } else {
            "QUICK SKIRMISH SETUP"
        };
        center_text(title, VIEW_W * 0.5, 92.0, 34.0, CRIMSON);

        let f_len = data.factions.len();
        let p1_idx = data.factions.iter().position(|f| f.id == self.setup.player_faction).unwrap_or(0);
        let p2_idx = data.factions.iter().position(|f| f.id == self.setup.enemy_faction).unwrap_or(0);
        let b_idx = BIOMES.iter().position(|(id, _)| *id == self.setup.biome).unwrap_or(0);

        let sx = 140.0;
        let sw = 620.0;

        let d1 = cycle_row(sx, 140.0, sw, "Left Army (P1):", &data.factions[p1_idx].name, mouse);
        if d1 != 0 {
            self.setup.player_faction = data.factions[wrap_index(f_len, p1_idx, d1)].id.clone();
        }

        let r_label = if self.setup.is_duel { "Right Army (P2):" } else { "Enemy Army (AI):" };
        let d2 = cycle_row(sx, 192.0, sw, r_label, &data.factions[p2_idx].name, mouse);
        if d2 != 0 {
            self.setup.enemy_faction = data.factions[wrap_index(f_len, p2_idx, d2)].id.clone();
        }

        let db = cycle_row(sx, 244.0, sw, "Battlefield Biome:", BIOMES[b_idx].1, mouse);
        if db != 0 {
            self.setup.biome = BIOMES[wrap_index(BIOMES.len(), b_idx, db)].0.to_owned();
        }

        if !self.setup.is_duel {
            let diff_str = match self.setup.difficulty {
                AiDifficulty::Squire => "Squire (Easy)",
                AiDifficulty::Warlord => "Warlord (Normal)",
                AiDifficulty::Tyrant => "Tyrant (Hard)",
            };
            let dd = cycle_row(sx, 296.0, sw, "AI Difficulty:", diff_str, mouse);
            if dd != 0 {
                let order = [AiDifficulty::Squire, AiDifficulty::Warlord, AiDifficulty::Tyrant];
                let cur = order.iter().position(|&d| d == self.setup.difficulty).unwrap_or(1);
                self.setup.difficulty = order[wrap_index(order.len(), cur, dd)];
            }
        }

        let max_lvl = data.upgrades.first().map(|u| u.levels.len()).unwrap_or(MAX_UPGRADE_LEVEL);
        let tier_label = format!("Level {} / {}", self.setup.upgrade_tier, max_lvl);
        let dt = cycle_row(sx, 348.0, sw, "Upgrade Tier:", &tier_label, mouse);
        if dt != 0 {
            self.setup.upgrade_tier = wrap_index(max_lvl + 1, self.setup.upgrade_tier as usize, dt) as u8;
        }

        // Right-hand live army preview parade
        let p1_fac = &data.factions[p1_idx];
        let p2_fac = &data.factions[p2_idx];
        parchment_box(795.0, 136.0, 355.0, 424.0);
        draw_text_crisp(&format!("{} (Left ->)", p1_fac.name), 812.0, 162.0, 18.0, faction_text_color(p1_fac));
        if let Some(tr) = p1_fac.faction_trait() {
            draw_text_crisp(&format!("Trait: {}", tr.name()), 812.0, 179.0, 14.0, CRIMSON);
        }
        for (i, u) in p1_fac.units.iter().enumerate() {
            let col = (i % 3) as f32;
            let row = (i / 3) as f32;
            let cx = 860.0 + col * 112.0;
            let feet_y = 232.0 + row * 70.0;
            draw_unit_preview(assets, u, p1_fac, cx, feet_y, 1.0, time, i as f32 * 0.9, 1.0);
            let short_name = u.name.split_whitespace().last().unwrap_or(&u.name);
            center_text(&format!("{}. {}", i + 1, short_name), cx, feet_y + 16.0, 13.0, SEPIA);
        }
        draw_line(815.0, 344.0, 1130.0, 344.0, 1.5, gold(0.65));
        draw_text_crisp(&format!("{} (<- Right)", p2_fac.name), 812.0, 368.0, 18.0, faction_text_color(p2_fac));
        if let Some(tr) = p2_fac.faction_trait() {
            draw_text_crisp(&format!("Trait: {}", tr.name()), 812.0, 385.0, 14.0, CRIMSON);
        }
        for (i, u) in p2_fac.units.iter().enumerate() {
            let col = (i % 3) as f32;
            let row = (i / 3) as f32;
            let cx = 860.0 + col * 112.0;
            let feet_y = 438.0 + row * 70.0;
            draw_unit_preview(assets, u, p2_fac, cx, feet_y, -1.0, time, i as f32 * 0.9 + 1.5, 1.0);
            let short_name = u.name.split_whitespace().last().unwrap_or(&u.name);
            center_text(&format!("{}. {}", i + 1, short_name), cx, feet_y + 16.0, 13.0, SEPIA);
        }

        if self.setup.is_duel {
            parchment_box(140.0, 420.0, 620.0, 116.0);
            draw_text_crisp("Player 1 (Left):  W/S Lane  |  A/D Unit  |  Space Deploy  |  Q Charge  |  Tab Auto", 160.0, 462.0, 15.0, SEPIA);
            draw_text_crisp("Player 2 (Right): Up/Down Lane  |  Left/Right Unit  |  Enter Deploy  |  / Charge", 160.0, 496.0, 15.0, SEPIA);
        }

        if ui_button(Rect::new(140.0, 590.0, 190.0, 50.0), "BACK", mouse, true, false) {
            return Err(());
        }
        if ui_button(Rect::new(920.0, 590.0, 230.0, 50.0), "TO BATTLE!", mouse, true, true) {
            return Ok(Some(self.setup.clone()));
        }
        Ok(None)
    }
}

// ── Campaign Faction Select ──────────────────────────────────────────────────

pub struct FactionSelectScreen {
    pub selected: usize,
}

impl FactionSelectScreen {
    pub fn new() -> Self {
        Self { selected: 0 }
    }

    pub fn update(&mut self, data: &GameData, assets: &AssetStore, mouse: Vec2, time: f32) -> Result<Option<String>, ()> {
        draw_rectangle(0.0, 0.0, VIEW_W, VIEW_H, VELLUM);
        parchment_box(60.0, 32.0, 1160.0, 656.0);
        center_text("CHOOSE YOUR BANNER - CONQUEST CAMPAIGN", VIEW_W * 0.5, 78.0, 30.0, CRIMSON);

        for (i, f) in data.factions.iter().enumerate() {
            let rect = Rect::new(92.0, 114.0 + i as f32 * 76.0, 320.0, 64.0);
            let active = i == self.selected;
            let hovered = rect.contains(mouse);
            draw_rectangle(rect.x, rect.y, rect.w, rect.h, if active { gold(0.28) } else if hovered { gold(0.14) } else { vellum(0.98) });
            draw_rectangle(rect.x, rect.y, 12.0, rect.h, rgb(f.color));
            draw_rectangle_lines(rect.x, rect.y, rect.w, rect.h, if active { 2.5 } else { 1.5 }, if active { CRIMSON } else { ink(0.75) });
            draw_text_crisp(&f.name, rect.x + 24.0, rect.y + 38.0, 20.0, SEPIA);
            if hovered && is_mouse_button_pressed(MouseButton::Left) {
                self.selected = i;
            }
        }

        let fac = &data.factions[self.selected];
        parchment_box(440.0, 114.0, 740.0, 464.0);
        draw_rectangle(442.0, 116.0, 736.0, 10.0, rgb(fac.color));
        draw_text_crisp(&fac.name, 464.0, 154.0, 26.0, faction_text_color(fac));
        draw_text_crisp(&fac.tagline, 464.0, 178.0, 16.0, ink(0.84));

        if let Some(tr) = fac.faction_trait() {
            draw_rectangle(464.0, 188.0, 696.0, 42.0, gold(0.20));
            draw_rectangle_lines(464.0, 188.0, 696.0, 42.0, 1.2, GOLD);
            draw_text_crisp(&format!("TRAIT: {}", tr.name()), 474.0, 205.0, 15.0, CRIMSON);
            draw_text_crisp(tr.description(), 474.0, 223.0, 14.0, SEPIA);
        }

        draw_text_crisp("UNIT ROSTER (Slots 1-2 Free, 3-6 Unlockable with Gold)", 464.0, 245.0, 14.0, CRIMSON);
        for (i, u) in fac.units.iter().enumerate() {
            let col = (i % 2) as f32;
            let row = (i / 2) as f32;
            let cx0 = 464.0 + col * 354.0;
            let cy0 = 252.0 + row * 100.0;
            let cw = 342.0;
            let ch = 92.0;
            draw_rectangle(cx0, cy0, cw, ch, vellum(0.88));
            draw_rectangle_lines(cx0, cy0, cw, ch, 1.2, ink(0.55));

            // Parchment stage box for animated character preview
            draw_rectangle(cx0 + 8.0, cy0 + 6.0, 80.0, 80.0, Color::new(0.89, 0.82, 0.68, 1.0));
            draw_rectangle_lines(cx0 + 8.0, cy0 + 6.0, 80.0, 80.0, 1.0, ink(0.45));
            draw_unit_preview(assets, u, fac, cx0 + 48.0, cy0 + 74.0, 1.0, time, i as f32 * 0.8, 1.0);

            draw_text_crisp(&format!("{}. {}", i + 1, u.name), cx0 + 98.0, cy0 + 24.0, 17.0, SEPIA);
            let cost_str = if u.unlock_gold == 0 {
                "Free".to_owned()
            } else {
                format!("{}g", u.unlock_gold)
            };
            draw_text_crisp(
                &format!("{}  |  {}", role_label(u.role), cost_str),
                cx0 + 98.0,
                cy0 + 44.0,
                14.0,
                faction_text_color(fac),
            );
            draw_text_crisp(
                &format!("HP {:.0}  ATK {:.0}  ARM {:.0}", u.hp, u.attack, u.armor),
                cx0 + 98.0,
                cy0 + 63.0,
                14.0,
                ink(0.85),
            );
            draw_text_crisp(
                &format!("SPD {:.0}  CD {:.1}s", u.speed, u.cooldown_sec),
                cx0 + 98.0,
                cy0 + 81.0,
                14.0,
                ink(0.82),
            );
        }

        if ui_button(Rect::new(92.0, 608.0, 190.0, 48.0), "BACK", mouse, true, false) {
            return Err(());
        }
        if ui_button(Rect::new(940.0, 608.0, 240.0, 48.0), "BEGIN CONQUEST", mouse, true, true) {
            return Ok(Some(fac.id.clone()));
        }
        Ok(None)
    }
}

// ── World Map Screen ─────────────────────────────────────────────────────────

pub enum MapAction {
    None,
    Attack(String),
    WarCamp,
    MainMenu,
}

pub struct WorldMapScreen {
    pub selected_id: String,
    pulse_clock: f32,
}

impl WorldMapScreen {
    pub fn new(save: &CampaignSave, data: &GameData) -> Self {
        let initial = save
            .attackable_territories(data)
            .first()
            .map(|t| t.id.clone())
            .or_else(|| save.owned.first().cloned())
            .unwrap_or_else(|| data.campaign.territories[0].id.clone());
        Self {
            selected_id: initial,
            pulse_clock: 0.0,
        }
    }

    pub fn update(&mut self, save: &CampaignSave, data: &GameData, assets: &AssetStore, dt: f32, mouse: Vec2) -> MapAction {
        self.pulse_clock += dt;

        if let Some(tex) = assets.get("map:world") {
            draw_texture_ex(
                tex,
                0.0,
                0.0,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(vec2(VIEW_W, VIEW_H)),
                    ..Default::default()
                },
            );
        } else {
            draw_rectangle(0.0, 0.0, VIEW_W, VIEW_H, VELLUM);
        }

        // Road connections
        for t in &data.campaign.territories {
            for nid in &t.neighbors {
                if t.id < *nid {
                    let other = data.territory(nid);
                    draw_line(
                        t.map_pos[0],
                        t.map_pos[1],
                        other.map_pos[0],
                        other.map_pos[1],
                        2.5,
                        ink(0.45),
                    );
                }
            }
        }

        let attackable = save.attackable_territories(data);
        let pulse = 0.5 + 0.5 * (self.pulse_clock * 5.0).sin();

        // Territory pins
        for t in &data.campaign.territories {
            let owned = save.is_owned(&t.id);
            let can_attack = attackable.iter().any(|a| a.id == t.id);
            let owner_fac = if owned {
                data.faction(&save.faction_id)
            } else {
                data.faction(&t.faction)
            };
            let pos = vec2(t.map_pos[0], t.map_pos[1]);
            let r = if t.tier == 3 { 16.0 } else if t.tier == 2 { 13.0 } else { 11.0 };

            if can_attack {
                draw_circle_lines(pos.x, pos.y, r + 5.0 + pulse * 3.0, 2.5, gold(0.65 + 0.35 * pulse));
            }
            if t.id == self.selected_id {
                draw_circle_lines(pos.x, pos.y, r + 4.0, 3.0, WHITE);
            }

            draw_circle(pos.x, pos.y, r, rgb(owner_fac.color));
            draw_circle_lines(pos.x, pos.y, r, 2.0, SEPIA);
            if owned {
                draw_circle(pos.x, pos.y, 4.0, GOLD);
            }

            if pos.distance(mouse) <= r + 6.0 && is_mouse_button_pressed(MouseButton::Left) {
                self.selected_id = t.id.clone();
            }
        }

        // Top HUD bar
        parchment_box(16.0, 12.0, 1248.0, 50.0);
        let p_fac = data.faction(&save.faction_id);
        draw_text_crisp(&p_fac.name, 34.0, 44.0, 22.0, faction_text_color(p_fac));
        center_text(&format!("TERRITORIES: {} / 18", save.owned.len()), 520.0, 44.0, 20.0, SEPIA);
        draw_text_crisp(&format!("GOLD: {}g", save.gold), 810.0, 44.0, 22.0, CRIMSON);

        if ui_button(Rect::new(960.0, 18.0, 145.0, 38.0), "WAR CAMP", mouse, true, false) {
            return MapAction::WarCamp;
        }
        if ui_button(Rect::new(1114.0, 18.0, 138.0, 38.0), "MENU", mouse, true, false) {
            return MapAction::MainMenu;
        }

        // Bottom-left selected territory card
        let sel: &TerritoryDef = data.territory(&self.selected_id);
        let sel_owned = save.is_owned(&sel.id);
        let sel_attackable = attackable.iter().any(|a| a.id == sel.id);
        let garrison_fac = if sel_owned { p_fac } else { data.faction(&sel.faction) };

        parchment_box(16.0, 488.0, 400.0, 216.0);
        draw_text_crisp(&sel.name, 34.0, 522.0, 24.0, CRIMSON);
        draw_text_crisp(
            &format!("{}  |  Tier {}", garrison_fac.name, sel.tier),
            34.0,
            548.0,
            16.0,
            faction_text_color(garrison_fac),
        );
        if sel_owned {
            draw_text_crisp("Status: CONQUERED", 34.0, 578.0, 17.0, FOREST_TEXT);
        } else {
            let reward = 180 + sel.tier as u32 * 140;
            draw_text_crisp(
                &format!("Garrison: Slots {:?} (Upgrades Lv {})", sel.garrison_slots, sel.upgrade_level),
                34.0,
                576.0,
                15.0,
                SEPIA,
            );
            draw_text_crisp(&format!("Capture Bonus: +{}g", reward), 34.0, 598.0, 16.0, GOLD_TEXT);
            if !sel_attackable {
                draw_text_crisp("Capture an adjacent territory first.", 34.0, 622.0, 15.0, ink(0.82));
            }
        }

        if ui_button(
            Rect::new(34.0, 642.0, 364.0, 46.0),
            if sel_owned { "OWNED" } else { "ATTACK TERRITORY" },
            mouse,
            sel_attackable,
            sel_attackable,
        ) {
            return MapAction::Attack(sel.id.clone());
        }

        MapAction::None
    }
}

// ── War Camp / Upgrade Forge ─────────────────────────────────────────────────

pub enum WarCampAction {
    None,
    Changed,
    Back,
}

pub struct WarCampScreen;

impl WarCampScreen {
    pub fn update(save: &mut CampaignSave, data: &GameData, assets: &AssetStore, mouse: Vec2, time: f32) -> WarCampAction {
        draw_rectangle(0.0, 0.0, VIEW_W, VIEW_H, VELLUM);
        parchment_box(36.0, 24.0, 1208.0, 672.0);
        let fac = data.faction(&save.faction_id);

        draw_text_crisp(&format!("WAR CAMP - {}", fac.name), 64.0, 68.0, 28.0, CRIMSON);
        draw_text_crisp(&format!("TREASURY: {}g", save.gold), 940.0, 68.0, 24.0, SEPIA);

        let mut action = WarCampAction::None;

        // Left: Unit Unlocks (Slots 1..6)
        draw_text_crisp("RECRUITMENT ROSTER", 64.0, 110.0, 20.0, SEPIA);
        for (i, u) in fac.units.iter().enumerate() {
            let slot = i + 1;
            let ry = 128.0 + i as f32 * 80.0;
            parchment_box(64.0, ry, 550.0, 70.0);
            let unlocked = save.unlocked_slots.contains(&slot);

            draw_rectangle(74.0, ry + 6.0, 56.0, 58.0, Color::new(0.89, 0.82, 0.68, 1.0));
            draw_rectangle_lines(74.0, ry + 6.0, 56.0, 58.0, 1.0, ink(0.35));
            draw_unit_preview(
                assets,
                u,
                fac,
                102.0,
                ry + 56.0,
                1.0,
                time,
                i as f32 * 0.7,
                if unlocked { 1.0 } else { 0.45 },
            );

            draw_text_crisp(&format!("{}. {}", slot, u.name), 142.0, ry + 28.0, 19.0, SEPIA);
            draw_text_crisp(
                &format!("HP {:.0}  ATK {:.0}  CD {:.1}s", u.hp, u.attack, u.cooldown_sec),
                142.0,
                ry + 52.0,
                14.0,
                ink(0.82),
            );
            if unlocked {
                center_text("UNLOCKED", 522.0, ry + 42.0, 16.0, FOREST_TEXT);
            } else {
                let can_buy = save.gold >= u.unlock_gold;
                if ui_button(
                    Rect::new(436.0, ry + 16.0, 164.0, 38.0),
                    &format!("UNLOCK {}g", u.unlock_gold),
                    mouse,
                    can_buy,
                    can_buy,
                ) {
                    save.gold -= u.unlock_gold;
                    save.unlocked_slots.push(slot);
                    action = WarCampAction::Changed;
                }
            }
        }

        // Right: 5 Global Upgrades
        draw_text_crisp("ARMY UPGRADES (Levels 1-10)", 656.0, 110.0, 20.0, SEPIA);
        for (i, upg) in data.upgrades.iter().enumerate() {
            let ry = 128.0 + i as f32 * 96.0;
            parchment_box(656.0, ry, 560.0, 84.0);
            let lvl = save.upgrade_level(&upg.id);
            let max_lvl = upg.levels.len();
            draw_text_crisp(&format!("{} (Lv {}/{})", upg.name, lvl, max_lvl), 674.0, ry + 28.0, 19.0, SEPIA);
            draw_text_crisp(&upg.description, 674.0, ry + 50.0, 14.0, ink(0.82));

            // Level pips
            for p in 0..max_lvl {
                let group_gap = if p >= 5 { 6.0 } else { 0.0 };
                let px = 678.0 + p as f32 * 22.0 + group_gap;
                draw_rectangle(px, ry + 60.0, 16.0, 10.0, if (p as u8) < lvl { GOLD } else { ink(0.2) });
            }

            if (lvl as usize) >= upg.levels.len() {
                center_text("MAXED", 1126.0, ry + 48.0, 16.0, GOLD_TEXT);
            } else {
                let cost = upg.levels[lvl as usize].cost_gold;
                let can_buy = save.gold >= cost;
                if ui_button(
                    Rect::new(1038.0, ry + 22.0, 164.0, 40.0),
                    &format!("UPGRADE {}g", cost),
                    mouse,
                    can_buy,
                    can_buy,
                ) {
                    save.gold -= cost;
                    save.upgrades.insert(upg.id.clone(), lvl + 1);
                    action = WarCampAction::Changed;
                }
            }
        }

        if ui_button(Rect::new(980.0, 628.0, 236.0, 48.0), "BACK TO MAP", mouse, true, true) {
            return WarCampAction::Back;
        }
        action
    }
}

// ── Post-Battle & Campaign Victory ───────────────────────────────────────────

pub struct BattleSummary {
    pub outcome: BattleOutcome,
    pub is_campaign: bool,
    pub territory_name: Option<String>,
    pub left_name: String,
    pub right_name: String,
    pub final_control: f32,
    pub duration_sec: f32,
    pub kills: u32,
    pub losses: u32,
    pub kill_gold: u32,
    pub capture_bonus: u32,
    pub speed_bonus: u32,
}

pub enum PostBattleAction {
    None,
    Continue,
    Rematch,
    MainMenu,
}

pub fn draw_post_battle(summary: &BattleSummary, is_duel: bool, mouse: Vec2) -> PostBattleAction {
    draw_rectangle(0.0, 0.0, VIEW_W, VIEW_H, Color::new(0.10, 0.08, 0.06, 0.72));
    parchment_box(310.0, 96.0, 660.0, 520.0);

    let title = if is_duel {
        match summary.outcome {
            BattleOutcome::LeftWin => "PLAYER 1 VICTORY!",
            _ => "PLAYER 2 VICTORY!",
        }
    } else {
        match summary.outcome {
            BattleOutcome::LeftWin => "VICTORY!",
            _ => "DEFEAT",
        }
    };
    let tcol = if summary.outcome == BattleOutcome::LeftWin { GOLD_TEXT } else { CRIMSON };
    center_text(title, VIEW_W * 0.5, 162.0, 44.0, tcol);

    if let Some(ref tname) = summary.territory_name {
        center_text(&format!("Battle for {tname}"), VIEW_W * 0.5, 198.0, 20.0, SEPIA);
    } else {
        center_text(&format!("{} vs {}", summary.left_name, summary.right_name), VIEW_W * 0.5, 198.0, 20.0, SEPIA);
    }

    let x = 365.0;
    let secs = summary.duration_sec.round() as u32;
    draw_text_crisp(&format!("Final Territory Control: {:+.0}", summary.final_control), x, 256.0, 20.0, SEPIA);
    draw_text_crisp(&format!("Battle Duration: {}:{:02}", secs / 60, secs % 60), x, 288.0, 20.0, SEPIA);
    draw_text_crisp(&format!("Enemies Slain: {}   |   Friendly Losses: {}", summary.kills, summary.losses), x, 320.0, 20.0, SEPIA);

    if summary.is_campaign {
        draw_line(x, 344.0, 915.0, 344.0, 1.5, gold(0.7));
        draw_text_crisp(&format!("Kill Bounties: +{}g", summary.kill_gold), x, 376.0, 20.0, SEPIA);
        draw_text_crisp(&format!("Territory Capture Bonus: +{}g", summary.capture_bonus), x, 406.0, 20.0, SEPIA);
        draw_text_crisp(&format!("Speed Bonus: +{}g", summary.speed_bonus), x, 436.0, 20.0, SEPIA);
        let total = summary.kill_gold + summary.capture_bonus + summary.speed_bonus;
        draw_text_crisp(&format!("TOTAL GOLD EARNED: +{}g", total), x, 476.0, 24.0, CRIMSON);

        if ui_button(Rect::new(510.0, 534.0, 260.0, 50.0), "CONTINUE", mouse, true, true) {
            return PostBattleAction::Continue;
        }
    } else {
        if ui_button(Rect::new(370.0, 534.0, 240.0, 50.0), "REMATCH", mouse, true, true) {
            return PostBattleAction::Rematch;
        }
        if ui_button(Rect::new(670.0, 534.0, 240.0, 50.0), "MAIN MENU", mouse, true, false) {
            return PostBattleAction::MainMenu;
        }
    }
    PostBattleAction::None
}

pub fn draw_campaign_victory(save: &CampaignSave, data: &GameData, mouse: Vec2) -> bool {
    draw_rectangle(0.0, 0.0, VIEW_W, VIEW_H, VELLUM);
    parchment_box(240.0, 80.0, 800.0, 560.0);
    let fac = data.faction(&save.faction_id);

    center_text("THE SHATTERED MARCHES CONQUERED!", VIEW_W * 0.5, 146.0, 34.0, CRIMSON);
    center_text(&format!("Hail the Sovereign of {}", fac.name), VIEW_W * 0.5, 186.0, 22.0, faction_text_color(fac));

    let x = 320.0;
    draw_text_crisp(&format!("Territories Held: {} / 18", save.owned.len()), x, 256.0, 22.0, SEPIA);
    draw_text_crisp(&format!("Battles Fought: {}  (Won: {})", save.battles_fought, save.battles_won), x, 294.0, 22.0, SEPIA);
    draw_text_crisp(&format!("Total Enemies Slain: {}", save.units_slain), x, 332.0, 22.0, SEPIA);
    draw_text_crisp(&format!("Total Gold Plundered: {}g", save.gold_earned_total), x, 370.0, 22.0, SEPIA);
    draw_text_crisp(&format!("Campaign Time: {}m {}s", save.playtime_seconds / 60, save.playtime_seconds % 60), x, 408.0, 22.0, SEPIA);

    ui_button(Rect::new(500.0, 540.0, 280.0, 52.0), "RETURN TO MAIN MENU", mouse, true, true)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseAction {
    None,
    Resume,
    Settings,
    QuitToMenu,
}

pub fn draw_pause_overlay(mouse: Vec2) -> PauseAction {
    draw_rectangle(0.0, 0.0, VIEW_W, VIEW_H, Color::new(0.08, 0.06, 0.05, 0.68));
    parchment_box(440.0, 180.0, 400.0, 330.0);
    center_text("BATTLE PAUSED", VIEW_W * 0.5, 236.0, 32.0, CRIMSON);

    if ui_button(Rect::new(495.0, 276.0, 290.0, 48.0), "RESUME (ESC)", mouse, true, true) {
        return PauseAction::Resume;
    }
    if ui_button(Rect::new(495.0, 340.0, 290.0, 48.0), "SETTINGS", mouse, true, false) {
        return PauseAction::Settings;
    }
    if ui_button(Rect::new(495.0, 404.0, 290.0, 48.0), "RETREAT TO MENU", mouse, true, false) {
        return PauseAction::QuitToMenu;
    }
    PauseAction::None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    None,
    Changed,
    Back,
}

pub fn draw_settings_screen(
    settings: &mut GameSettings,
    mouse: Vec2,
    overlay: bool,
) -> SettingsAction {
    if overlay {
        draw_rectangle(0.0, 0.0, VIEW_W, VIEW_H, Color::new(0.08, 0.06, 0.05, 0.72));
    } else {
        draw_rectangle(0.0, 0.0, VIEW_W, VIEW_H, VELLUM);
    }

    parchment_box(220.0, 56.0, 840.0, 608.0);
    center_text("SETTINGS", VIEW_W * 0.5, 112.0, 36.0, CRIMSON);

    let sx = 276.0;
    let sw = 728.0;
    let mut action = SettingsAction::None;

    // 1. Sound Effects
    let d_sound = cycle_row(
        sx,
        152.0,
        sw,
        "Sound Effects:",
        if settings.sound_enabled { "ON" } else { "OFF" },
        mouse,
    );
    draw_text_crisp(
        "Play combat, warhorn, and UI sound effects (Shortcut: M)",
        sx,
        204.0,
        14.0,
        ink(0.84),
    );
    if d_sound != 0 {
        settings.sound_enabled = !settings.sound_enabled;
        action = SettingsAction::Changed;
    }

    // 2. Master Volume
    const VOLS: [u8; 4] = [25, 50, 75, 100];
    let v_idx = VOLS
        .iter()
        .position(|&v| v == settings.volume_percent)
        .unwrap_or(3);
    let d_vol = cycle_row(
        sx,
        236.0,
        sw,
        "Master Volume:",
        &format!("{}%", VOLS[v_idx]),
        mouse,
    );
    draw_text_crisp("Adjust overall volume level", sx, 288.0, 14.0, ink(0.84));
    if d_vol != 0 {
        settings.volume_percent = VOLS[wrap_index(VOLS.len(), v_idx, d_vol)];
        action = SettingsAction::Changed;
    }

    // 3. Screen Shake
    const SHAKES: [ScreenShakeMode; 3] = [
        ScreenShakeMode::Full,
        ScreenShakeMode::BattlefieldOnly,
        ScreenShakeMode::Off,
    ];
    let s_idx = SHAKES
        .iter()
        .position(|&m| m == settings.screen_shake)
        .unwrap_or(1);
    let d_shake = cycle_row(
        sx,
        320.0,
        sw,
        "Screen Shake:",
        settings.screen_shake.label(),
        mouse,
    );
    draw_text_crisp(settings.screen_shake.description(), sx, 372.0, 14.0, ink(0.84));
    if d_shake != 0 {
        settings.screen_shake = SHAKES[wrap_index(SHAKES.len(), s_idx, d_shake)];
        action = SettingsAction::Changed;
    }

    // 4. Gold Bounty Popups
    let d_pop = cycle_row(
        sx,
        404.0,
        sw,
        "Gold Bounty Popups:",
        if settings.floating_popups { "ON" } else { "OFF" },
        mouse,
    );
    draw_text_crisp(
        "Show floating +gold numbers on enemy kills",
        sx,
        456.0,
        14.0,
        ink(0.84),
    );
    if d_pop != 0 {
        settings.floating_popups = !settings.floating_popups;
        action = SettingsAction::Changed;
    }

    // 5. Charge Lane Alert
    let d_alert = cycle_row(
        sx,
        488.0,
        sw,
        "Charge Lane Alert:",
        if settings.charge_lane_alert { "ON" } else { "OFF" },
        mouse,
    );
    draw_text_crisp(
        "Highlight your active lane red when Q Charge is ready",
        sx,
        540.0,
        14.0,
        ink(0.84),
    );
    if d_alert != 0 {
        settings.charge_lane_alert = !settings.charge_lane_alert;
        action = SettingsAction::Changed;
    }

    if ui_button(
        Rect::new(sx, 582.0, 230.0, 48.0),
        "RESET DEFAULTS",
        mouse,
        true,
        false,
    ) {
        *settings = GameSettings::default();
        action = SettingsAction::Changed;
    }
    if ui_button(
        Rect::new(sx + sw - 200.0, 582.0, 200.0, 48.0),
        "BACK",
        mouse,
        true,
        true,
    ) {
        return SettingsAction::Back;
    }

    action
}
