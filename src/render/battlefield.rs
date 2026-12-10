//! Biome backdrop, 8 lane guides, depth-sorted ink units + projectiles.

use macroquad::prelude::*;

use crate::data::GameData;
use crate::sim::{
    lane_y, BattleState, Side, UnitAnimState, UnitEntity, CHARGE_MAX, FIELD_X_MAX, FIELD_X_MIN,
    FIELD_Y_MAX, FIELD_Y_MIN, LANES, LANE_H, VIEW_H, VIEW_W,
};

use super::assets::{
    draw_backdrop_fallback, draw_unit_sprite_or_fallback, unit_target_height, AssetStore,
};
use super::vfx::VfxSystem;
use super::text::draw_text_bold;
use super::{rgb, CRIMSON, GOLD, SEPIA};

const FIELD_W: f32 = FIELD_X_MAX - FIELD_X_MIN;
const FIELD_H: f32 = FIELD_Y_MAX - FIELD_Y_MIN;
/// Width of the heraldic strip standing at each camp edge.
const CAMP_STRIP: f32 = 8.0;

fn tint(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

fn camp_strip(x: f32, color: Color) {
    draw_rectangle(x, FIELD_Y_MIN, CAMP_STRIP, FIELD_H, tint(color, 0.55));
    draw_rectangle(x + CAMP_STRIP * 0.5 - 1.0, FIELD_Y_MIN, 2.0, FIELD_H, tint(SEPIA, 0.45));
    for lane in 0..LANES {
        let y = FIELD_Y_MIN + lane as f32 * LANE_H + LANE_H * 0.5;
        draw_circle(x + CAMP_STRIP * 0.5, y, 2.5, GOLD);
    }
}

/// Draw the whole battlefield in logical space (camera already set).
/// `hover_lane`/`hover_side` highlight the deployment cursor lane.
pub fn draw_battlefield(
    state: &BattleState,
    data: &GameData,
    assets: &AssetStore,
    vfx: &VfxSystem,
    biome: &str,
    is_duel: bool,
    charge_lane_alert: bool,
    time: f32,
) {
    let _ = data;
    let left_color = rgb(state.left.faction.color);
    let left_accent = rgb(state.left.faction.accent);
    let right_color = rgb(state.right.faction.color);
    let right_accent = rgb(state.right.faction.accent);

    match assets.background(biome) {
        Some(tex) => draw_texture_ex(
            tex,
            0.0,
            0.0,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(VIEW_W, VIEW_H)),
                ..Default::default()
            },
        ),
        None => draw_backdrop_fallback(biome, time),
    }

    for lane in 0..LANES {
        let y = FIELD_Y_MIN + lane as f32 * LANE_H;
        if lane % 2 == 0 {
            draw_rectangle(FIELD_X_MIN, y, FIELD_W, LANE_H, tint(SEPIA, 0.05));
        }
        draw_line(FIELD_X_MIN, y, FIELD_X_MAX, y, 1.0, tint(SEPIA, 0.08));
    }
    draw_line(FIELD_X_MIN, FIELD_Y_MAX, FIELD_X_MAX, FIELD_Y_MAX, 1.0, tint(SEPIA, 0.08));

    for (idx, (selected, color)) in [
        (state.left.selected_lane, left_color),
        (state.right.selected_lane, right_color),
    ]
    .iter()
    .enumerate()
    {
        if (*selected as usize) < LANES {
            let y = FIELD_Y_MIN + *selected as f32 * LANE_H;
            let charge_ready = charge_lane_alert
                && ((idx == 0 && state.left.charge >= CHARGE_MAX)
                    || (idx == 1 && is_duel && state.right.charge >= CHARGE_MAX));
            let cy = y + LANE_H * 0.5;

            if charge_ready {
                let pulse = 0.5 + 0.5 * (time * 8.0).sin();
                let red_fill = Color::new(0.88, 0.14, 0.12, 0.22 + 0.14 * pulse);
                let red_edge = Color::new(0.96, 0.20, 0.16, 0.72 + 0.24 * pulse);
                draw_rectangle(FIELD_X_MIN, y, FIELD_W, LANE_H, red_fill);
                draw_line(FIELD_X_MIN, y, FIELD_X_MAX, y, 2.5, red_edge);
                draw_line(FIELD_X_MIN, y + LANE_H, FIELD_X_MAX, y + LANE_H, 2.5, red_edge);
            } else {
                draw_rectangle(FIELD_X_MIN, y, FIELD_W, LANE_H, tint(*color, 0.10));
                draw_line(FIELD_X_MIN, y + LANE_H, FIELD_X_MAX, y + LANE_H, 1.5, tint(*color, 0.22));
            }

            let ptr_fill = if charge_ready {
                Color::new(0.92, 0.16, 0.14, 1.0)
            } else {
                *color
            };
            let ptr_thick = if charge_ready { 2.2 } else { 1.5 };

            if idx == 0 {
                let px = FIELD_X_MIN - 16.0;
                draw_triangle(
                    vec2(px, cy - 10.0),
                    vec2(px, cy + 10.0),
                    vec2(px + 13.0, cy),
                    ptr_fill,
                );
                draw_triangle_lines(
                    vec2(px, cy - 10.0),
                    vec2(px, cy + 10.0),
                    vec2(px + 13.0, cy),
                    ptr_thick,
                    GOLD,
                );
                if charge_ready {
                    draw_rectangle(FIELD_X_MIN + 10.0, cy - 10.0, 84.0, 20.0, Color::new(0.18, 0.04, 0.04, 0.78));
                    draw_text_bold("Q CHARGE!", FIELD_X_MIN + 14.0, cy + 5.0, 14.0, GOLD);
                }
            } else {
                let px = FIELD_X_MAX + 16.0;
                draw_triangle(
                    vec2(px, cy - 10.0),
                    vec2(px, cy + 10.0),
                    vec2(px - 13.0, cy),
                    ptr_fill,
                );
                draw_triangle_lines(
                    vec2(px, cy - 10.0),
                    vec2(px, cy + 10.0),
                    vec2(px - 13.0, cy),
                    ptr_thick,
                    GOLD,
                );
                if charge_ready {
                    draw_rectangle(FIELD_X_MAX - 96.0, cy - 10.0, 84.0, 20.0, Color::new(0.18, 0.04, 0.04, 0.78));
                    draw_text_bold("/ CHARGE!", FIELD_X_MAX - 92.0, cy + 5.0, 14.0, GOLD);
                }
            }
        }
    }

    camp_strip(FIELD_X_MIN, left_color);
    camp_strip(FIELD_X_MAX - CAMP_STRIP, right_color);
    draw_rectangle_lines(
        FIELD_X_MIN - 3.0,
        FIELD_Y_MIN - 4.0,
        FIELD_W + 6.0,
        FIELD_H + 8.0,
        1.5,
        tint(SEPIA, 0.30),
    );

    let mut order: Vec<&UnitEntity> = state.units.iter().collect();
    order.sort_unstable_by(|a, b| a.lane.cmp(&b.lane).then(a.y_jitter.total_cmp(&b.y_jitter)));

    for u in order {
        let (color, accent) = match u.side {
            Side::Left => (left_color, left_accent),
            Side::Right => (right_color, right_accent),
        };
        let fx = u.x;
        let fy = lane_y(u.lane) + u.y_jitter;
        let facing = u.side.dir();
        let scale = 1.0;

        let eff_speed = u.speed * u.speed_mult();
        let walk_phase = if u.state == UnitAnimState::Marching {
            time * (eff_speed / 6.5).clamp(5.5, 18.0) + u.id as f32 * 1.73
        } else {
            0.0
        };
        let attack_lunge = match u.state {
            UnitAnimState::Windup => (1.0 - u.state_timer / u.windup_sec.max(1e-3)).clamp(0.0, 1.0),
            UnitAnimState::Recovering => {
                (u.state_timer / u.recover_sec.max(1e-3)).clamp(0.0, 1.0)
            }
            _ => 0.0,
        };
        let dying_alpha = if u.state == UnitAnimState::Dying {
            (u.state_timer / 2.0).clamp(0.0, 1.0)
        } else {
            1.0
        };

        let shadow_scale = if u.state == UnitAnimState::Marching {
            1.0 - 0.14 * walk_phase.sin().abs()
        } else {
            1.0
        };
        draw_ellipse(
            fx,
            fy + 2.0,
            10.0 * scale * shadow_scale,
            3.2 * scale * shadow_scale,
            0.0,
            Color::new(0.06, 0.05, 0.04, 0.25 * dying_alpha),
        );
        draw_ellipse_lines(
            fx,
            fy + 1.0,
            11.5 * scale,
            4.0 * scale,
            0.0,
            1.2,
            tint(color, 0.35 * dying_alpha),
        );

        if u.state == UnitAnimState::Marching && dying_alpha > 0.5 {
            let dust_t = (walk_phase / std::f32::consts::PI).fract();
            for p in 0..2 {
                let pf = p as f32;
                let t = (dust_t + pf * 0.45).fract();
                let dx = fx - facing * (5.0 + t * 10.0);
                let dy = fy + 1.5 - t * 3.5 - pf * 0.8;
                let r = 2.4 * (1.0 - t) * scale;
                if r > 0.25 {
                    draw_circle(dx, dy, r, Color::new(0.45, 0.38, 0.30, 0.32 * (1.0 - t)));
                }
            }
        }

        if u.charge_buff_timer > 0.0 {
            let pulse = 0.5 + 0.18 * (time * 9.0 + u.id as f32).sin();
            for i in 0..3 {
                let step = i as f32;
                draw_ellipse(
                    fx - facing * (7.0 + step * 6.0),
                    fy + 2.0 - step * 0.7,
                    (7.5 - step * 0.9) * scale,
                    (2.4 - step * 0.45) * scale,
                    0.0,
                    tint(GOLD, (0.42 - step * 0.11).max(0.0) * pulse),
                );
            }
            draw_ellipse_lines(
                fx,
                fy + 2.0,
                13.0 * scale,
                4.5 * scale,
                0.0,
                1.8,
                tint(GOLD, 0.55 * pulse),
            );
        }

        if u.shield_wall_active && dying_alpha > 0.2 {
            draw_ellipse_lines(
                fx,
                fy + 1.0,
                14.0 * scale,
                5.0 * scale,
                0.0,
                1.6,
                tint(GOLD, 0.72 * dying_alpha),
            );
        }

        if u.bloodlust_stacks > 0 && dying_alpha > 0.2 {
            let pulse = 0.65 + 0.35 * (time * 10.0 + u.id as f32).sin();
            draw_ellipse_lines(
                fx,
                fy + 1.0,
                12.5 * scale,
                4.4 * scale,
                0.0,
                1.8,
                tint(CRIMSON, 0.80 * pulse * dying_alpha),
            );
            for s in 0..u.bloodlust_stacks {
                let dx = fx - 5.0 + s as f32 * 5.0;
                draw_circle(dx, fy - 27.0 * scale, 2.0, tint(CRIMSON, dying_alpha));
            }
        }

        let faction_id = state.side(u.side).faction.id.as_str();
        draw_unit_sprite_or_fallback(
            assets,
            faction_id,
            u.slot,
            u.role,
            u.weapon,
            color,
            accent,
            fx,
            fy,
            facing,
            scale,
            u.state,
            u.charge_buff_timer > 0.0,
            walk_phase,
            attack_lunge,
            u.hit_flash,
            dying_alpha,
        );

        if u.first_strike_ready && dying_alpha > 0.2 {
            let gx = fx + facing * 10.0 * scale;
            let gy = fy - 14.0 * scale;
            draw_circle(gx, gy, 2.5, Color::new(0.28, 0.85, 0.45, 0.85 * dying_alpha));
        }

        if u.burn_timer > 0.0 && dying_alpha > 0.2 {
            for k in 0..3 {
                let kf = k as f32;
                let phase = time * 12.0 + kf * 2.1 + u.id as f32;
                let bx = fx + (phase.sin() * 5.0) * scale;
                let by = fy - (10.0 + kf * 6.0 + phase.cos().abs() * 5.0) * scale;
                draw_circle(
                    bx,
                    by,
                    2.4 - kf * 0.4,
                    Color::new(0.96, 0.42 + kf * 0.14, 0.10, 0.88 * dying_alpha),
                );
            }
        }

        if u.hp < u.max_hp {
            let frac = (u.hp / u.max_hp.max(1e-3)).clamp(0.0, 1.0);
            let w = 18.0 * scale;
            let bx = fx - w * 0.5;
            let sprite_h = if assets.has_unit_art(faction_id, u.slot) {
                unit_target_height(u.role) * scale + 5.0
            } else {
                23.0 * scale
            };
            let by = fy - sprite_h;
            draw_rectangle(bx, by, w, 3.0, Color::new(0.05, 0.04, 0.03, 0.55));
            let hp_color = mix(CRIMSON, Color::new(0.28, 0.52, 0.24, 1.0), frac);
            draw_rectangle(bx + 0.5, by + 0.5, (w - 1.0) * frac, 2.0, tint(hp_color, dying_alpha));
        }
    }

    for p in &state.projectiles {
        let (px, py) = p.pos();
        let accent = match p.side {
            Side::Left => left_accent,
            Side::Right => right_accent,
        };
        let dir = if p.target_x >= p.start_x { 1.0 } else { -1.0 };

        if p.siege {
            for i in 0..3 {
                let step = i as f32;
                draw_circle(
                    px - dir * (5.0 + step * 5.0),
                    py + step * 1.5,
                    3.6 - step * 0.9,
                    tint(GOLD, 0.32 - step * 0.09),
                );
            }
            draw_circle(px, py, 6.0, Color::new(0.13, 0.11, 0.09, 1.0));
            draw_circle_lines(px, py, 6.0, 1.2, tint(accent, 0.75));
        } else {
            draw_line(px - dir * 8.0, py + 1.6, px + dir * 4.0, py - 1.2, 1.6, tint(SEPIA, 0.9));
            draw_circle(px + dir * 5.0, py - 1.4, 1.7, tint(accent, 0.9));
            draw_line(px - dir * 8.0, py + 1.6, px - dir * 4.0, py + 1.2, 1.0, tint(accent, 0.6));
        }
    }

    vfx.draw();
}
