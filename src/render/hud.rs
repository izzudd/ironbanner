//! Parchment battle HUD: Territory Control Bar, timer, Charge gauge, gold,
//! 6 unit cards with cooldown sweeps (SPEC §3.2–3.4, §7.1).
//!
//! Everything is drawn in logical 1280×720 space — the caller has already set
//! the letterboxed `GameCamera`. Drawing is idempotent, so the shared top bar
//! can be painted by both HUD calls in a duel without artifacts.

use macroquad::prelude::*;

use crate::data::{UnitDef, UnitRole, WeaponKind};
use crate::render::text::{draw_text_bold, draw_text_crisp, measure_text_bold, measure_text_crisp};
use crate::render::{rgb, CRIMSON, FOREST_TEXT, GOLD, GOLD_TEXT, SEPIA, VELLUM};
use crate::sim::{BattleState, Side, SideState, CHARGE_MAX, VIEW_H, VIEW_W};

// ── Top: Territory Control Bar ──────────────────────────────────────────────
const BAR_X: f32 = 340.0;
const BAR_Y: f32 = 24.0;
const BAR_W: f32 = 600.0;
const BAR_H: f32 = 18.0;

// ── Top corners: per-side Charge panel (full mode) ──────────────────────────
const PANEL_W: f32 = 200.0;
const PANEL_H: f32 = 88.0;
const PANEL_Y: f32 = 10.0;

// ── Bottom: unit cards (must stay inside y 620..720) ────────────────────────
const CARD_W: f32 = 96.0;
const CARD_H: f32 = 82.0;
const CARD_GAP: f32 = 4.0;
const CARD_Y: f32 = 630.0;

const SLOTS: usize = 6;

/// Draw the HUD for one side in logical space (camera already set).
/// Left HUD anchors bottom-left, Right HUD bottom-right (duel mode).
/// `compact` hides the unit-card row (used when two HUDs share the screen).
pub fn draw_hud(state: &BattleState, side: Side, compact: bool) {
    draw_control_bar(state);
    if compact {
        draw_compact_panel(state, side);
    } else {
        draw_side_panel(state, side);
        draw_card_row(state, side);
    }
}

// ── Colour helpers ─────────────────────────────────────────────────────────

fn ink(a: f32) -> Color {
    Color::new(SEPIA.r, SEPIA.g, SEPIA.b, a)
}

fn gold(a: f32) -> Color {
    Color::new(GOLD.r, GOLD.g, GOLD.b, a)
}

fn vellum(a: f32) -> Color {
    Color::new(VELLUM.r, VELLUM.g, VELLUM.b, a)
}

/// Linear blend; `t == 0` is `a`, `t == 1` is `b`.
fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

fn center_text(text: &str, cx: f32, baseline: f32, size: f32, col: Color) {
    let w = measure_text_crisp(text, size).width;
    draw_text_crisp(text, cx - w * 0.5, baseline, size, col);
}

fn center_bold(text: &str, cx: f32, baseline: f32, size: f32, col: Color) {
    let w = measure_text_bold(text, size).width;
    draw_text_bold(text, cx - w * 0.5, baseline, size, col);
}

fn right_text(text: &str, right: f32, baseline: f32, size: f32, col: Color) {
    let w = measure_text_crisp(text, size).width;
    draw_text_crisp(text, right - w, baseline, size, col);
}

/// Shorten `text` with a trailing `..` until it fits `max_w` at `size`.
fn fit_text(text: &str, size: u16, max_w: f32) -> String {
    let fsize = size as f32;
    if measure_text_crisp(text, fsize).width <= max_w {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut probe = out.clone();
        probe.push(ch);
        probe.push_str("..");
        if measure_text_crisp(&probe, fsize).width > max_w {
            break;
        }
        out.push(ch);
    }
    out.push_str("..");
    out
}

/// Vellum sheet with an ink border, an inner gold rule and a soft drop shadow.
fn parchment_panel(x: f32, y: f32, w: f32, h: f32) {
    draw_rectangle(x + 2.0, y + 3.0, w, h, ink(0.22));
    draw_rectangle(x, y, w, h, vellum(0.93));
    draw_rectangle_lines(x, y, w, h, 2.0, ink(0.78));
    draw_rectangle_lines(x + 3.0, y + 3.0, w - 6.0, h - 6.0, 1.0, gold(0.55));
}

/// Slow gold throb driven by the battle clock (no wall-time dependency).
fn pulse(state: &BattleState) -> f32 {
    0.5 + 0.5 * (state.time_left * 7.0).sin()
}

fn panel_x(side: Side) -> f32 {
    match side {
        Side::Left => 20.0,
        Side::Right => VIEW_W - 20.0 - PANEL_W,
    }
}

// ── Territory Control Bar + timer + gold ───────────────────────────────────

fn draw_control_bar(state: &BattleState) {
    let cx = BAR_X + BAR_W * 0.5;
    let frame_x = BAR_X - 3.0;
    let frame_y = BAR_Y - 3.0;
    let frame_w = BAR_W + 6.0;
    let frame_h = BAR_H + 6.0;

    draw_rectangle(BAR_X + 2.0, BAR_Y + 4.0, BAR_W, BAR_H, ink(0.20));
    draw_rectangle(frame_x, frame_y, frame_w, frame_h, vellum(0.94));

    // Left grows with control, Right grows with the deficit; they meet at the
    // split marker, so the ink front reads as ground taken.
    let frac = ((state.control + 100.0) / 200.0).clamp(0.0, 1.0);
    let left_w = BAR_W * frac;
    let lcol = mix(rgb(state.left.faction.color), SEPIA, 0.12);
    let rcol = mix(rgb(state.right.faction.color), SEPIA, 0.12);
    draw_rectangle(BAR_X, BAR_Y, left_w.max(1.0), BAR_H, lcol);
    draw_rectangle(BAR_X + left_w, BAR_Y, (BAR_W - left_w).max(1.0), BAR_H, rcol);

    // Cartographic hairlines across the bar.
    for i in 1..4 {
        let gx = BAR_X + BAR_W * (i as f32 / 4.0);
        draw_line(gx, BAR_Y, gx, BAR_Y + BAR_H, 1.0, vellum(0.18));
    }
    draw_line(BAR_X, BAR_Y + 1.0, BAR_X + BAR_W, BAR_Y + 1.0, 1.0, vellum(0.28));

    // Center split marker.
    draw_line(cx, BAR_Y - 5.0, cx, BAR_Y + BAR_H + 5.0, 3.0, ink(0.9));
    draw_line(cx, BAR_Y - 5.0, cx, BAR_Y + BAR_H + 5.0, 1.5, gold(0.95));

    draw_rectangle_lines(frame_x, frame_y, frame_w, frame_h, 2.0, gold(0.95));
    draw_rectangle_lines(
        frame_x - 1.5,
        frame_y - 1.5,
        frame_w + 3.0,
        frame_h + 3.0,
        1.5,
        ink(0.7),
    );

    // Numeric control value inside a dark ink pill so it's always crisp on any faction color.
    let ctl = format!("{:+.0}", state.control);
    let cw = measure_text_bold(&ctl, 13.0).width;
    let pill_w = (cw + 14.0).max(34.0);
    draw_rectangle(cx - pill_w * 0.5, BAR_Y + 1.0, pill_w, BAR_H - 2.0, ink(0.86));
    draw_text_bold(&ctl, cx - cw * 0.5, BAR_Y + 13.0, 13.0, VELLUM);

    // Battle timer inside a parchment pill beneath the bar.
    let secs = state.time_left.max(0.0).ceil() as u32;
    let timer = format!("{}:{:02}", secs / 60, secs % 60);
    let tw = measure_text_bold(&timer, 20.0).width;
    let timer_w = (tw + 32.0).max(88.0);
    parchment_panel(cx - timer_w * 0.5, BAR_Y + BAR_H + 8.0, timer_w, 28.0);
    center_bold(&timer, cx, BAR_Y + BAR_H + 28.0, 20.0, SEPIA);

    // Shortcut hint pill.
    draw_rectangle(232.0, 4.0, 152.0, 18.0, vellum(0.92));
    draw_rectangle_lines(232.0, 4.0, 152.0, 18.0, 1.0, ink(0.65));
    draw_text_crisp("ESC Pause | M Mute", 238.0, 16.0, 12.0, ink(0.85));

    // Gold tallies inside parchment pills beside the bar ends.
    parchment_panel(BAR_X - 102.0, BAR_Y - 3.0, 92.0, 24.0);
    draw_coin(BAR_X - 88.0, BAR_Y + 9.0);
    draw_text_bold(&state.left.gold.to_string(), BAR_X - 76.0, BAR_Y + 14.0, 16.0, SEPIA);
    parchment_panel(BAR_X + BAR_W + 10.0, BAR_Y - 3.0, 92.0, 24.0);
    draw_coin(BAR_X + BAR_W + 88.0, BAR_Y + 9.0);
    right_text(
        &state.right.gold.to_string(),
        BAR_X + BAR_W + 76.0,
        BAR_Y + 14.0,
        16.0,
        SEPIA,
    );
}

fn draw_coin(x: f32, y: f32) {
    draw_circle(x, y, 7.0, GOLD);
    draw_circle_lines(x, y, 7.0, 1.5, ink(0.82));
    draw_line(x, y - 3.5, x, y + 3.5, 1.2, ink(0.5));
}

// ── Full mode: charge panel + auto badge + card row ────────────────────────

fn draw_side_panel(state: &BattleState, side: Side) {
    let s = state.side(side);
    let x = panel_x(side);
    let y = PANEL_Y;
    parchment_panel(x, y, PANEL_W, PANEL_H);

    let title = fit_text(&s.faction.name, 14, PANEL_W - 16.0);
    draw_text_crisp(&title, x + 8.0, y + 20.0, 14.0, ink(0.9));

    let full = s.charge >= CHARGE_MAX;
    let throb = pulse(state);
    draw_text_crisp("CHARGE", x + 8.0, y + 40.0, 14.0, ink(0.85));
    if full {
        right_text("Q CHARGE!", x + PANEL_W - 8.0, y + 40.0, 14.0, mix(CRIMSON, GOLD_TEXT, throb));
    }

    let bar_x = x + 8.0;
    let bar_y = y + 46.0;
    let bar_w = PANEL_W - 16.0;
    draw_rectangle(bar_x, bar_y, bar_w, 12.0, ink(0.28));
    let frac = (s.charge / CHARGE_MAX).clamp(0.0, 1.0);
    draw_rectangle(bar_x, bar_y, bar_w * frac, 12.0, gold(0.78));
    if full {
        draw_rectangle(
            bar_x - 4.0,
            bar_y - 4.0,
            bar_w + 8.0,
            20.0,
            gold(0.10 + 0.22 * throb),
        );
        draw_rectangle_lines(bar_x - 1.0, bar_y - 1.0, bar_w + 2.0, 14.0, 2.0, gold(0.55 + 0.45 * throb));
    } else {
        draw_rectangle_lines(bar_x, bar_y, bar_w, 12.0, 1.0, ink(0.65));
    }

    auto_badge(s, x + 8.0, y + PANEL_H - 24.0);
}

/// Pill badge: gold-filled when auto-deploy is on, hollow ink outline when off.
fn auto_badge(s: &SideState, x: f32, y: f32) {
    let w = 48.0;
    let h = 16.0;
    if s.auto_deploy {
        draw_rectangle(x, y, w, h, gold(0.9));
        draw_rectangle_lines(x, y, w, h, 1.0, ink(0.8));
        draw_text_crisp("AUTO", x + 7.0, y + 12.0, 14.0, ink(0.95));
    } else {
        draw_rectangle(x, y, w, h, vellum(0.65));
        draw_rectangle_lines(x, y, w, h, 1.0, ink(0.65));
        draw_text_crisp("AUTO", x + 7.0, y + 12.0, 14.0, ink(0.78));
    }
    draw_text_crisp("TAB", x + w + 6.0, y + 12.0, 14.0, ink(0.78));
}

fn draw_card_row(state: &BattleState, side: Side) {
    let s = state.side(side);
    let dir = match side {
        Side::Left => 1.0,
        Side::Right => -1.0,
    };
    let start = match side {
        Side::Left => 20.0,
        Side::Right => VIEW_W - 20.0 - CARD_W,
    };
    for slot in 0..SLOTS {
        let x = start + dir * slot as f32 * (CARD_W + CARD_GAP);
        if let Some(def) = s.faction.units.get(slot) {
            draw_card(s, slot, def, x);
        }
    }
}

fn draw_card(s: &SideState, slot: usize, def: &UnitDef, x: f32) {
    let y = CARD_Y;
    let unlocked = s.unlocked.get(slot).copied().unwrap_or(false);
    let selected = s.selected_unit.min(SLOTS - 1) == slot;
    let cd = s.cooldowns.get(slot).copied().unwrap_or(0.0);
    let eff = s.effective_cooldown(slot).max(0.001);
    let frac = (cd / eff).clamp(0.0, 1.0);

    draw_rectangle(x + 2.0, y + 3.0, CARD_W, CARD_H, ink(0.22));
    draw_rectangle(
        x,
        y,
        CARD_W,
        CARD_H,
        if unlocked { VELLUM } else { mix(VELLUM, SEPIA, 0.22) },
    );
    draw_rectangle_lines(x, y, CARD_W, CARD_H, 1.5, ink(0.8));

    // Slot key hint (1–6).
    draw_rectangle(x + 5.0, y + 5.0, 15.0, 15.0, ink(0.85));
    draw_text_crisp(&(slot + 1).to_string(), x + 9.0, y + 17.0, 14.0, VELLUM);

    let gcol = if unlocked { ink(0.88) } else { ink(0.62) };
    draw_role_glyph(def.role, x + CARD_W - 20.0, y + 15.0, gcol);

    let name = fit_text(&def.name, 14, CARD_W - 10.0);
    draw_text_crisp(
        &name,
        x + 5.0,
        y + 40.0,
        14.0,
        if unlocked { ink(0.95) } else { ink(0.72) },
    );
    let wlabel = match def.weapon {
        WeaponKind::Melee => "MELEE",
        WeaponKind::Ranged => "RANGED",
        WeaponKind::Siege => "SIEGE",
    };
    draw_text_crisp(wlabel, x + 5.0, y + 54.0, 14.0, ink(0.78));

    // Cooldown veil drains top-down as the recruit becomes available.
    if unlocked && frac > 0.0 {
        let veil = (CARD_H - 2.0) * frac;
        draw_rectangle(x + 1.0, y + 1.0, CARD_W - 2.0, veil, ink(0.42));
        draw_line(
            x + 1.0,
            y + 1.0 + veil,
            x + CARD_W - 1.0,
            y + 1.0 + veil,
            1.0,
            gold(0.45),
        );
    }

    let status_y = y + CARD_H - 7.0;
    if !unlocked {
        draw_padlock(x + CARD_W * 0.5, y + CARD_H - 26.0, ink(0.72));
        let cost = format!("{}g", def.unlock_gold);
        center_text(&cost, x + CARD_W * 0.5, status_y, 14.0, SEPIA);
    } else if cd > 0.05 {
        let label = format!("{cd:.1}s");
        draw_rectangle(x + 12.0, status_y - 13.0, CARD_W - 24.0, 16.0, ink(0.86));
        center_text(&label, x + CARD_W * 0.5, status_y, 14.0, VELLUM);
    } else {
        center_text("READY", x + CARD_W * 0.5, status_y, 14.0, FOREST_TEXT);
    }

    if selected {
        draw_rectangle_lines(
            x - 2.0,
            y - 2.0,
            CARD_W + 4.0,
            CARD_H + 4.0,
            3.0,
            GOLD,
        );
    }
}

// ── Compact mode: bottom-corner strip (duel) ────────────────────────────────

fn draw_compact_panel(state: &BattleState, side: Side) {
    let s = state.side(side);
    let w = 340.0;
    let h = 88.0;
    let x = match side {
        Side::Left => 16.0,
        Side::Right => VIEW_W - 16.0 - w,
    };
    let y = VIEW_H - 10.0 - h;
    parchment_panel(x, y, w, h);

    // Gold.
    draw_coin(x + 18.0, y + 20.0);
    draw_text_crisp(&s.gold.to_string(), x + 30.0, y + 25.0, 17.0, ink(0.9));

    // Selected unit slot, name, and readiness.
    let sel = s.selected_unit.min(SLOTS - 1);
    if let Some(def) = s.faction.units.get(sel) {
        let cd = s.cooldowns.get(sel).copied().unwrap_or(0.0);
        let status = if !s.unlocked.get(sel).copied().unwrap_or(false) {
            "LOCKED".to_owned()
        } else if cd > 0.05 {
            format!("{cd:.1}s")
        } else {
            "READY".to_owned()
        };
        let label = fit_text(&format!("[{}] {} ({})", sel + 1, def.name, status), 14, w - 140.0);
        draw_text_crisp(&label, x + 76.0, y + 25.0, 14.0, ink(0.92));
    }

    // 6 mini slot dots showing unlocked & cooldown readiness.
    for slot in 0..SLOTS {
        let dx = x + 16.0 + slot as f32 * 18.0;
        let dy = y + 40.0;
        let unlocked = s.unlocked.get(slot).copied().unwrap_or(false);
        let ready = unlocked && s.cooldowns.get(slot).copied().unwrap_or(1.0) <= 0.05;
        let col = if !unlocked {
            ink(0.18)
        } else if ready {
            gold(0.95)
        } else {
            ink(0.45)
        };
        draw_circle(dx, dy, 5.0, col);
        if slot == sel {
            draw_circle_lines(dx, dy, 7.0, 1.5, CRIMSON);
        }
    }

    // Auto-deploy badge on the far edge of the strip.
    let bx = x + w - 84.0;
    auto_badge(s, bx, y + 32.0);

    // Charge meter.
    let full = s.charge >= CHARGE_MAX;
    let throb = pulse(state);
    let label_x = match side {
        Side::Left => x + 10.0,
        Side::Right => x + w - 10.0,
    };
    let bar_x = x + 98.0;
    let bar_y = y + 60.0;
    let bar_w = w - 112.0;
    if full {
        let txt = match side {
            Side::Left => "Q CHARGE!",
            Side::Right => "/ CHARGE!",
        };
        let col = mix(CRIMSON, GOLD_TEXT, throb);
        match side {
            Side::Left => {
                draw_text_crisp(txt, label_x, y + 71.0, 14.0, col);
            }
            Side::Right => right_text(txt, label_x, y + 71.0, 14.0, col),
        }
    } else {
        match side {
            Side::Left => {
                draw_text_crisp("CHARGE", label_x, y + 71.0, 14.0, ink(0.85));
            }
            Side::Right => right_text("CHARGE", label_x, y + 71.0, 14.0, ink(0.85)),
        }
    }

    draw_rectangle(bar_x, bar_y, bar_w, 12.0, ink(0.28));
    let frac = (s.charge / CHARGE_MAX).clamp(0.0, 1.0);
    draw_rectangle(bar_x, bar_y, bar_w * frac, 12.0, gold(0.78));
    if full {
        draw_rectangle(
            bar_x - 4.0,
            bar_y - 4.0,
            bar_w + 8.0,
            20.0,
            gold(0.10 + 0.22 * throb),
        );
        draw_rectangle_lines(bar_x - 1.0, bar_y - 1.0, bar_w + 2.0, 14.0, 2.0, gold(0.55 + 0.45 * throb));
    } else {
        draw_rectangle_lines(bar_x, bar_y, bar_w, 12.0, 1.0, ink(0.65));
    }
}

// ── Glyphs (primitives only, no sprite dependency) ─────────────────────────

fn draw_role_glyph(role: UnitRole, cx: f32, cy: f32, col: Color) {
    match role {
        UnitRole::Infantry | UnitRole::Skirmisher => {
            // Sword: blade, crossguard, pommel.
            draw_line(cx - 6.0, cy + 7.0, cx + 5.0, cy - 5.0, 2.0, col);
            draw_triangle(
                vec2(cx + 5.0, cy - 5.0),
                vec2(cx + 3.0, cy - 7.0),
                vec2(cx + 7.0, cy - 8.0),
                col,
            );
            draw_line(cx - 2.0, cy + 1.0, cx + 4.0, cy + 6.0, 1.5, col);
            draw_circle(cx - 7.0, cy + 8.0, 1.6, col);
        }
        UnitRole::Archer => {
            let arc = [
                (cx + 4.0, cy - 9.0),
                (cx + 8.0, cy - 5.0),
                (cx + 9.5, cy),
                (cx + 8.0, cy + 5.0),
                (cx + 4.0, cy + 9.0),
            ];
            for pair in arc.windows(2) {
                draw_line(pair[0].0, pair[0].1, pair[1].0, pair[1].1, 2.0, col);
            }
            draw_line(cx + 4.0, cy - 9.0, cx + 4.0, cy + 9.0, 1.0, col);
            draw_line(cx - 6.0, cy, cx + 9.0, cy, 1.2, col);
        }
        UnitRole::Reach => {
            // Pike: long shaft with a leaf head.
            draw_line(cx - 8.0, cy + 9.0, cx + 6.0, cy - 6.0, 2.0, col);
            draw_triangle(
                vec2(cx + 5.0, cy - 11.0),
                vec2(cx + 3.0, cy - 4.0),
                vec2(cx + 9.0, cy - 6.0),
                col,
            );
        }
        UnitRole::Cavalry => {
            draw_rectangle(cx - 8.0, cy - 2.0, 11.0, 5.0, col);
            draw_triangle(
                vec2(cx + 3.0, cy - 1.0),
                vec2(cx + 9.0, cy - 9.0),
                vec2(cx + 9.5, cy - 2.5),
                col,
            );
            draw_line(cx - 7.0, cy + 3.0, cx - 8.0, cy + 8.0, 1.6, col);
            draw_line(cx - 1.0, cy + 3.0, cx, cy + 8.0, 1.6, col);
            draw_line(cx + 3.0, cy + 3.0, cx + 3.0, cy + 7.0, 1.6, col);
        }
        UnitRole::Tank => {
            draw_rectangle(cx - 7.0, cy - 8.0, 14.0, 10.0, col);
            draw_triangle(
                vec2(cx - 7.0, cy + 1.0),
                vec2(cx + 7.0, cy + 1.0),
                vec2(cx, cy + 9.0),
                col,
            );
        }
        UnitRole::Behemoth => {
            draw_circle(cx, cy - 1.0, 8.0, col);
            draw_rectangle(cx - 5.0, cy + 5.0, 10.0, 4.0, col);
            draw_circle(cx - 3.0, cy - 2.0, 1.8, VELLUM);
            draw_circle(cx + 3.0, cy - 2.0, 1.8, VELLUM);
        }
        UnitRole::Mage => {
            draw_circle(cx, cy, 5.0, col);
            draw_line(cx, cy - 10.0, cx, cy - 7.0, 1.6, col);
            draw_line(cx, cy + 7.0, cx, cy + 10.0, 1.6, col);
            draw_line(cx - 10.0, cy, cx - 7.0, cy, 1.6, col);
            draw_line(cx + 7.0, cy, cx + 10.0, cy, 1.6, col);
        }
        UnitRole::Siege => {
            draw_triangle(
                vec2(cx - 9.0, cy + 8.0),
                vec2(cx + 9.0, cy + 8.0),
                vec2(cx, cy - 1.0),
                col,
            );
            draw_line(cx - 4.0, cy + 3.0, cx + 7.0, cy - 8.0, 2.0, col);
            draw_circle(cx + 8.0, cy - 9.0, 2.4, col);
        }
        UnitRole::Breacher => {
            draw_rectangle(cx - 8.0, cy - 5.0, 14.0, 6.0, col);
            draw_circle(cx - 7.0, cy + 4.0, 2.0, col);
            draw_circle(cx + 4.0, cy + 4.0, 2.0, col);
            draw_triangle(
                vec2(cx + 6.0, cy - 8.0),
                vec2(cx + 6.0, cy - 2.0),
                vec2(cx + 11.0, cy - 5.0),
                col,
            );
        }
    }
}

fn draw_padlock(cx: f32, cy: f32, col: Color) {
    draw_rectangle(cx - 6.0, cy - 1.0, 12.0, 10.0, col);
    draw_line(cx - 4.0, cy - 1.0, cx - 4.0, cy - 5.0, 1.5, col);
    draw_line(cx + 4.0, cy - 1.0, cx + 4.0, cy - 5.0, 1.5, col);
    draw_line(cx - 4.0, cy - 5.0, cx + 4.0, cy - 5.0, 1.5, col);
}
