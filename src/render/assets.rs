//! Texture loading with graceful ink-silhouette fallbacks (PLAN §3.2).
//!
//! `AssetStore` loads whatever PNGs exist under `assets/`; everything else is
//! drawn procedurally as woodcut ink silhouettes so all six factions stay
//! playable before their sheets are painted.

use macroquad::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::data::faction::{UnitRole, WeaponKind};
use crate::sim::{UnitAnimState, FIELD_Y_MAX, FIELD_Y_MIN, LANE_H, VIEW_H, VIEW_W};

use super::{CRIMSON, GOLD, SEPIA, VELLUM};

/// Every texture the game knows about, as `(key, relative path)`.
/// A missing file is not an error — callers fall back to procedural ink.
pub const ASSET_FILES: &[(&str, &str)] = &[
    ("ui:title", "assets/ui/title_banner.png"),
    ("map:world", "assets/maps/world_map.png"),
    ("bg:sunlit_causeway", "assets/backgrounds/sunlit_causeway.png"),
    ("bg:obsidian_gate", "assets/backgrounds/obsidian_gate.png"),
    ("bg:whispering_canopy", "assets/backgrounds/whispering_canopy.png"),
    ("bg:frostbite_gorge", "assets/backgrounds/frostbite_gorge.png"),
    ("bg:basalt_bridge", "assets/backgrounds/basalt_bridge.png"),
    ("bg:marrowfen_marsh", "assets/backgrounds/marrowfen_marsh.png"),
    ("units:iron_crown", "assets/sprites/iron_crown_units.png"),
    ("units:frostfang_clans", "assets/sprites/frostfang_clans_units.png"),
    ("units:verdant_wardens", "assets/sprites/verdant_wardens_units.png"),
    ("units:cragborn_host", "assets/sprites/cragborn_host_units.png"),
    ("units:ashen_covenant", "assets/sprites/ashen_covenant_units.png"),
    ("units:cinderborn_pact", "assets/sprites/cinderborn_pact_units.png"),
];

pub const FACTION_IDS: &[&str] = &[
    "iron_crown",
    "verdant_wardens",
    "frostfang_clans",
    "cragborn_host",
    "ashen_covenant",
    "cinderborn_pact",
];

pub struct AssetStore {
    pub textures: HashMap<String, Texture2D>,
    pub unit_sprites: HashMap<(String, usize), Texture2D>,
    pub unit_anims: HashMap<(String, usize), Texture2D>,
}

impl AssetStore {
    /// Try to load every known PNG under `assets/`; missing files are simply
    /// absent from the map — callers fall back to procedural ink rendering.
    pub async fn load() -> Self {
        let mut textures = HashMap::new();
        for (key, path) in ASSET_FILES {
            if let Ok(bytes) = load_file(path).await {
                let texture = Texture2D::from_file_with_format(&bytes, Some(ImageFormat::Png));
                texture.set_filter(FilterMode::Linear);
                textures.insert((*key).to_owned(), texture);
            }
        }
        let mut unit_sprites = HashMap::new();
        let mut unit_anims = HashMap::new();
        for &fac in FACTION_IDS {
            for slot in 0..6 {
                let anim_path = format!("assets/sprites/units/{fac}_{slot}_anim.png");
                if let Ok(bytes) = load_file(&anim_path).await {
                    let texture = Texture2D::from_file_with_format(&bytes, Some(ImageFormat::Png));
                    texture.set_filter(FilterMode::Linear);
                    unit_anims.insert((fac.to_owned(), slot), texture);
                } else {
                    let path = format!("assets/sprites/units/{fac}_{slot}.png");
                    if let Ok(bytes) = load_file(&path).await {
                        let texture = Texture2D::from_file_with_format(&bytes, Some(ImageFormat::Png));
                        texture.set_filter(FilterMode::Linear);
                        unit_sprites.insert((fac.to_owned(), slot), texture);
                    }
                }
            }
        }
        Self {
            textures,
            unit_sprites,
            unit_anims,
        }
    }

    /// Load all textures and audio concurrently while rendering a steady 60 FPS
    /// loading bar every frame (prevents WebGL canvas blinking in browsers).
    pub async fn load_all_with_loading_screen(
        camera: &mut crate::render::GameCamera,
    ) -> (Self, crate::audio::AudioSystem) {
        enum LoadedAsset {
            Named(&'static str, Option<Vec<u8>>),
            UnitAnim(&'static str, usize, Vec<u8>),
            UnitStatic(&'static str, usize, Vec<u8>),
            UnitMissing,
        }

        let audio_done = Arc::new(AtomicUsize::new(0));
        let audio_job = macroquad::experimental::coroutines::start_coroutine(
            crate::audio::AudioSystem::load_counted(audio_done.clone()),
        );

        let queue: Arc<Mutex<Vec<LoadedAsset>>> = Arc::new(Mutex::new(Vec::new()));
        let active_files: Vec<(&'static str, &'static str)> = ASSET_FILES
            .iter()
            .copied()
            .filter(|(k, _)| !(cfg!(target_arch = "wasm32") && k.starts_with("units:")))
            .collect();

        let tex_total = active_files.len() + FACTION_IDS.len() * 6;
        let total = tex_total + crate::audio::SFX_COUNT;

        for (key, path) in active_files {
            let q = queue.clone();
            miniquad::fs::load_file(path, move |res| {
                q.lock().unwrap().push(LoadedAsset::Named(key, res.ok()));
            });
        }

        for &fac in FACTION_IDS {
            for slot in 0..6 {
                let q = queue.clone();
                let anim_path = format!("assets/sprites/units/{fac}_{slot}_anim.png");
                miniquad::fs::load_file(&anim_path, move |res| match res {
                    Ok(bytes) => {
                        q.lock()
                            .unwrap()
                            .push(LoadedAsset::UnitAnim(fac, slot, bytes));
                    }
                    Err(_) => {
                        let q2 = q.clone();
                        let static_path = format!("assets/sprites/units/{fac}_{slot}.png");
                        miniquad::fs::load_file(&static_path, move |res2| {
                            let item = match res2 {
                                Ok(bytes) => LoadedAsset::UnitStatic(fac, slot, bytes),
                                Err(_) => LoadedAsset::UnitMissing,
                            };
                            q2.lock().unwrap().push(item);
                        });
                    }
                });
            }
        }

        let mut textures = HashMap::new();
        let mut unit_sprites = HashMap::new();
        let mut unit_anims = HashMap::new();
        let mut tex_done = 0usize;

        while tex_done < tex_total || !audio_job.is_done() {
            let mut batch = Vec::new();
            {
                let mut guard = queue.lock().unwrap();
                let take_n = guard.len().min(2);
                if take_n > 0 {
                    batch.extend(guard.drain(..take_n));
                }
            }

            for item in batch {
                match item {
                    LoadedAsset::Named(k, Some(bytes)) => {
                        let texture = Texture2D::from_file_with_format(&bytes, Some(ImageFormat::Png));
                        texture.set_filter(FilterMode::Linear);
                        textures.insert(k.to_owned(), texture);
                    }
                    LoadedAsset::UnitAnim(fac, slot, bytes) => {
                        let texture = Texture2D::from_file_with_format(&bytes, Some(ImageFormat::Png));
                        texture.set_filter(FilterMode::Linear);
                        unit_anims.insert((fac.to_owned(), slot), texture);
                    }
                    LoadedAsset::UnitStatic(fac, slot, bytes) => {
                        let texture = Texture2D::from_file_with_format(&bytes, Some(ImageFormat::Png));
                        texture.set_filter(FilterMode::Linear);
                        unit_sprites.insert((fac.to_owned(), slot), texture);
                    }
                    LoadedAsset::Named(_, None) | LoadedAsset::UnitMissing => {}
                }
                tex_done += 1;
            }

            let done = tex_done + audio_done.load(Ordering::Relaxed);
            draw_loading_frame(camera, done, total);
            next_frame().await;
        }

        let audio = audio_job
            .retrieve()
            .unwrap_or_else(crate::audio::AudioSystem::empty_for_test);
        (
            Self {
                textures,
                unit_sprites,
                unit_anims,
            },
            audio,
        )
    }

    pub fn get(&self, key: &str) -> Option<&Texture2D> {
        self.textures.get(key)
    }

    /// Biome backdrop texture key, e.g. "bg:sunlit_causeway".
    pub fn background(&self, biome: &str) -> Option<&Texture2D> {
        self.get(&format!("bg:{biome}"))
    }

    /// Faction sprite-sheet key, e.g. "units:iron_crown".
    pub fn faction_sheet(&self, faction_id: &str) -> Option<&Texture2D> {
        self.get(&format!("units:{faction_id}"))
    }

    /// Individual cropped unit sprite (`slot` is 0..6).
    pub fn unit_sprite(&self, faction_id: &str, slot: usize) -> Option<&Texture2D> {
        self.unit_sprites.get(&(faction_id.to_owned(), slot))
    }

    /// 4-frame articulated unit sprite strip (`slot` is 0..6).
    pub fn unit_anim(&self, faction_id: &str, slot: usize) -> Option<&Texture2D> {
        self.unit_anims.get(&(faction_id.to_owned(), slot))
    }

    /// True if either an animated strip or static sprite PNG is loaded for this unit.
    pub fn has_unit_art(&self, faction_id: &str, slot: usize) -> bool {
        self.unit_anim(faction_id, slot).is_some() || self.unit_sprite(faction_id, slot).is_some()
    }
}

fn draw_loading_frame(camera: &mut crate::render::GameCamera, done: usize, total: usize) {
    use crate::render::text::{draw_text_bold, draw_text_crisp, measure_text_bold, measure_text_crisp};

    camera.update();
    camera.begin();
    clear_background(Color::new(0.08, 0.06, 0.05, 1.0));

    let bw = 640.0;
    let bh = 210.0;
    let bx = (VIEW_W - bw) * 0.5;
    let by = (VIEW_H - bh) * 0.5;
    draw_rectangle(bx + 4.0, by + 5.0, bw, bh, Color::new(SEPIA.r, SEPIA.g, SEPIA.b, 0.35));
    draw_rectangle(bx, by, bw, bh, Color::new(VELLUM.r, VELLUM.g, VELLUM.b, 0.96));
    draw_rectangle_lines(bx, by, bw, bh, 2.0, SEPIA);
    draw_rectangle_lines(bx + 4.0, by + 4.0, bw - 8.0, bh - 8.0, 1.0, GOLD);

    let title = "IRONBANNER: CALL TO WAR";
    let tw = measure_text_bold(title, 30.0).width;
    draw_text_bold(title, VIEW_W * 0.5 - tw * 0.5, by + 64.0, 30.0, CRIMSON);

    let frac = if total > 0 {
        (done as f32 / total as f32).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let bar_w = 500.0;
    let bar_h = 22.0;
    let bar_x = (VIEW_W - bar_w) * 0.5;
    let bar_y = by + 104.0;
    draw_rectangle(bar_x, bar_y, bar_w, bar_h, Color::new(0.82, 0.76, 0.65, 1.0));
    draw_rectangle(bar_x + 2.0, bar_y + 2.0, (bar_w - 4.0) * frac, bar_h - 4.0, CRIMSON);
    draw_rectangle_lines(bar_x, bar_y, bar_w, bar_h, 2.0, SEPIA);

    let msg = format!("Muster of Arms... {done} / {total}");
    let mw = measure_text_crisp(&msg, 18.0).width;
    draw_text_crisp(&msg, VIEW_W * 0.5 - mw * 0.5, by + 162.0, 18.0, SEPIA);
    camera.end();
}

/// Target logical sprite height for each unit archetype.
pub fn unit_target_height(role: UnitRole) -> f32 {
    match role {
        UnitRole::Behemoth | UnitRole::Siege => 62.0,
        UnitRole::Breacher => 54.0,
        UnitRole::Cavalry | UnitRole::Tank => 50.0,
        _ => 42.0,
    }
}

/// Draw the unique 4-frame animated unit strip (or static sprite) when present,
/// with stride bob, squash-and-stretch, coiled windup, strike frame lunge,
/// hit-flash, and dying topple/fade; falls back to `draw_unit_fallback`.
#[allow(clippy::too_many_arguments)]
pub fn draw_unit_sprite_or_fallback(
    assets: &AssetStore,
    faction_id: &str,
    slot: usize,
    role: UnitRole,
    weapon: WeaponKind,
    color: Color,
    accent: Color,
    x: f32,
    y: f32,
    facing: f32,
    scale: f32,
    anim_state: UnitAnimState,
    is_charging: bool,
    walk_phase: f32,
    attack_lunge: f32,
    hit_flash: f32,
    dying_alpha: f32,
) {
    let alpha = dying_alpha.clamp(0.0, 1.0);
    if alpha <= 0.002 {
        return;
    }

    let dir = if facing < 0.0 { -1.0 } else { 1.0 };
    let (frame_idx, off_x, bob, rot, sx, sy) = match anim_state {
        UnitAnimState::Marching => {
            const CYCLE: [usize; 4] = [0, 1, 2, 1];
            let beat = ((walk_phase / std::f32::consts::FRAC_PI_2).floor() as i32).rem_euclid(4) as usize;
            let s = walk_phase.sin().abs();
            let bob_amp = match role {
                UnitRole::Siege | UnitRole::Breacher => 0.4,
                UnitRole::Cavalry => 1.8,
                _ => 1.0,
            };
            let rot = if is_charging { dir * 0.08 } else { 0.0 };
            (CYCLE[beat], 0.0, s * bob_amp * scale, rot, 1.0, 1.0)
        }
        UnitAnimState::Windup => {
            let lunge = attack_lunge.clamp(0.0, 1.0);
            (
                1,
                -dir * 2.5 * lunge * scale,
                0.0,
                -dir * 0.09 * lunge,
                1.0,
                1.0 - 0.04 * lunge,
            )
        }
        UnitAnimState::Recovering => {
            let lunge = attack_lunge.clamp(0.0, 1.0);
            let frame = if lunge > 0.28 { 3 } else { 1 };
            (
                frame,
                dir * 7.5 * lunge * scale,
                0.8 * lunge * scale,
                dir * 0.13 * lunge,
                1.0 + 0.05 * lunge,
                1.0,
            )
        }
        UnitAnimState::Dying => {
            let fall = 1.0 - alpha;
            (
                1,
                -dir * 10.0 * fall * scale,
                (fall * std::f32::consts::PI).sin() * 4.0 * scale,
                -dir * 1.25 * fall,
                1.0,
                1.0,
            )
        }
    };

    let tint = if hit_flash > 0.01 {
        Color::new(1.0, 0.78, 0.78, alpha)
    } else {
        Color::new(1.0, 1.0, 1.0, alpha)
    };

    if let Some(tex) = assets.unit_anim(faction_id, slot) {
        let frame_w = tex.width() / 4.0;
        let frame_h = tex.height().max(1.0);
        let base_h = unit_target_height(role) * scale * 1.18;
        let base_w = base_h * (frame_w / frame_h).max(0.25);
        let w = base_w * sx;
        let h = base_h * sy;
        let feet_anchor = 0.94;
        let draw_x = x + off_x - w * 0.5;
        let draw_y = y - h * feet_anchor - bob;
        draw_texture_ex(
            tex,
            draw_x,
            draw_y,
            tint,
            DrawTextureParams {
                source: Some(Rect::new(frame_idx as f32 * frame_w, 0.0, frame_w, frame_h)),
                dest_size: Some(vec2(w, h)),
                flip_x: dir < 0.0,
                rotation: rot,
                pivot: Some(vec2(x + off_x, y)),
                ..Default::default()
            },
        );
    } else if let Some(tex) = assets.unit_sprite(faction_id, slot) {
        let base_h = unit_target_height(role) * scale;
        let aspect = (tex.width() / tex.height().max(1.0)).max(0.25);
        let w = base_h * aspect * sx;
        let h = base_h * sy;
        let draw_x = x + off_x - w * 0.5;
        let draw_y = y - h - bob;
        draw_texture_ex(
            tex,
            draw_x,
            draw_y,
            tint,
            DrawTextureParams {
                dest_size: Some(vec2(w, h)),
                flip_x: dir < 0.0,
                rotation: rot,
                pivot: Some(vec2(x + off_x, y)),
                ..Default::default()
            },
        );
    } else {
        draw_unit_fallback(
            role,
            weapon,
            color,
            accent,
            x,
            y,
            facing,
            scale,
            walk_phase,
            attack_lunge,
            hit_flash,
            dying_alpha,
        );
    }
}

// ---------------------------------------------------------------------------
// Ink silhouette primitives
// ---------------------------------------------------------------------------

const fn ink_color(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba(r, g, b, 255)
}

fn fade(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

/// Local drawing frame for one soldier: origin at the feet, `+x` forward,
/// `+y` up, mirrored by `facing` and rotated forward by the attack lunge.
struct Ink {
    x: f32,
    y: f32,
    facing: f32,
    scale: f32,
    tilt: f32,
    push: f32,
    alpha: f32,
    flash: f32,
    walk: f32,
    bob: f32,
}

impl Ink {
    fn point(&self, lx: f32, ly: f32) -> Vec2 {
        let (sn, cs) = self.tilt.sin_cos();
        let lx = lx + self.push;
        let rx = lx * cs - ly * sn;
        let ry = lx * sn + ly * cs;
        vec2(self.x + rx * self.facing * self.scale, self.y - ry * self.scale)
    }

    /// Blend toward white for the hit flash, then apply the death fade.
    fn shade(&self, c: Color) -> Color {
        let f = self.flash.clamp(0.0, 1.0);
        Color::new(
            c.r + (1.0 - c.r) * f,
            c.g + (1.0 - c.g) * f,
            c.b + (1.0 - c.b) * f,
            c.a * self.alpha,
        )
    }

    /// Solid quad from a local rect: centre x, bottom y, width, height.
    fn rect(&self, cx: f32, bottom: f32, w: f32, h: f32, c: Color) {
        let half = w * 0.5;
        self.quad(
            [
                (cx - half, bottom),
                (cx + half, bottom),
                (cx + half, bottom + h),
                (cx - half, bottom + h),
            ],
            c,
        );
    }

    fn quad(&self, pts: [(f32, f32); 4], c: Color) {
        let col = self.shade(c);
        let p = pts.map(|(px, py)| self.point(px, py));
        draw_triangle(p[0], p[1], p[2], col);
        draw_triangle(p[0], p[2], p[3], col);
    }

    fn tri(&self, a: (f32, f32), b: (f32, f32), c: (f32, f32), col: Color) {
        let col = self.shade(col);
        draw_triangle(
            self.point(a.0, a.1),
            self.point(b.0, b.1),
            self.point(c.0, c.1),
            col,
        );
    }

    fn line(&self, a: (f32, f32), b: (f32, f32), w: f32, c: Color) {
        let col = self.shade(c);
        let (p, q) = (self.point(a.0, a.1), self.point(b.0, b.1));
        draw_line(p.x, p.y, q.x, q.y, (w * self.scale).max(1.0), col);
    }

    fn disc(&self, cx: f32, ly: f32, r: f32, c: Color) {
        let col = self.shade(c);
        let p = self.point(cx, ly);
        draw_circle(p.x, p.y, r * self.scale, col);
    }

    fn ellipse(&self, cx: f32, ly: f32, rx: f32, ry: f32, c: Color) {
        let col = self.shade(c);
        let centre = self.point(cx, ly);
        let segs = 14;
        let mut prev = self.point(cx + rx, ly);
        for k in 1..=segs {
            let t = k as f32 / segs as f32 * std::f32::consts::TAU;
            let p = self.point(cx + rx * t.cos(), ly + ry * t.sin());
            draw_triangle(centre, prev, p, col);
            prev = p;
        }
    }

    /// Arc of `segs` chords, angles in degrees measured from `+x`.
    fn arc(&self, cx: f32, ly: f32, r: f32, a0: f32, a1: f32, segs: u8, w: f32, c: Color) {
        let col = self.shade(c);
        let thickness = (w * self.scale).max(1.0);
        let mut prev = self.point(
            cx + r * a0.to_radians().cos(),
            ly + r * a0.to_radians().sin(),
        );
        for k in 1..=segs {
            let a = (a0 + (a1 - a0) * k as f32 / segs as f32).to_radians();
            let p = self.point(cx + r * a.cos(), ly + r * a.sin());
            draw_line(prev.x, prev.y, p.x, p.y, thickness, col);
            prev = p;
        }
    }
}

/// Two-legged soldier: swinging legs, tapered torso in faction colours,
/// helmeted head, arms, and an optional shield disc and sword.
fn humanoid(i: &Ink, h: f32, fill: Color, trim: Color, weapon: WeaponKind, shield: f32, blade: bool) {
    let bob = i.bob * (h / 30.0);
    let hip = 0.42 * h;
    let step = i.walk * 0.22 * hip;

    // Legs and feet, swinging out of phase.
    i.rect(-0.10 * h + step, 0.0, 0.11 * h, hip, SEPIA);
    i.rect(0.06 * h - step, 0.0, 0.11 * h, hip, SEPIA);
    i.rect(-0.11 * h + step, 0.0, 0.15 * h, 0.055 * h, SEPIA);
    i.rect(0.05 * h - step, 0.0, 0.15 * h, 0.055 * h, SEPIA);

    // Torso wedge and the faction tunic over it.
    i.quad(
        [
            (-0.15 * h, hip),
            (0.13 * h, hip),
            (0.10 * h, 0.76 * h + bob),
            (-0.11 * h, 0.76 * h + bob),
        ],
        SEPIA,
    );
    i.quad(
        [
            (-0.12 * h, hip + 0.02 * h),
            (0.09 * h, hip + 0.02 * h),
            (0.07 * h, 0.70 * h + bob),
            (-0.08 * h, 0.70 * h + bob),
        ],
        fill,
    );
    i.rect(0.0, hip + 0.01 * h, 0.23 * h, 0.035 * h, trim);

    // Head, helm band, plume.
    let head = 0.86 * h + bob;
    i.disc(0.0, head, 0.105 * h, SEPIA);
    i.rect(0.0, head + 0.05 * h, 0.21 * h, 0.055 * h, trim);
    i.line((-0.03 * h, head + 0.10 * h), (-0.08 * h, head + 0.20 * h), 0.03 * h, trim);

    // Arms: bent forward so the weapon hand clears the torso silhouette.
    i.line((0.06 * h, 0.70 * h + bob), (0.17 * h, 0.60 * h), 0.07 * h, SEPIA);
    i.line((0.17 * h, 0.60 * h), (0.26 * h, 0.51 * h), 0.06 * h, SEPIA);
    i.disc(0.26 * h, 0.51 * h, 0.048 * h, SEPIA);
    i.line((-0.06 * h, 0.70 * h + bob), (-0.16 * h, 0.52 * h), 0.055 * h, SEPIA);
    i.disc(-0.17 * h, 0.51 * h, 0.042 * h, SEPIA);

    if matches!(weapon, WeaponKind::Ranged) {
        i.line((-0.14 * h, 0.44 * h), (-0.23 * h, 0.74 * h), 0.05 * h, trim);
    }

    if shield > 0.0 {
        i.disc(0.18 * h, 0.50 * h, shield * h, trim);
        i.disc(0.18 * h, 0.50 * h, shield * h * 0.80, fill);
        i.disc(0.18 * h, 0.50 * h, shield * h * 0.25, trim);
    }

    if blade {
        i.line((0.19 * h, 0.46 * h), (0.31 * h, 0.88 * h), 0.045 * h, trim);
        i.line((0.14 * h, 0.44 * h), (0.24 * h, 0.40 * h), 0.035 * h, SEPIA);
    }
}

fn draw_cavalry(i: &Ink, h: f32, fill: Color, trim: Color, weapon: WeaponKind) {
    let bob = i.bob * 0.8;
    let top = 0.50 * h + bob;

    // Four legs, alternating diagonal gait, with hooves planted on the ground.
    for (k, x) in [-0.24f32, -0.10, 0.12, 0.26].iter().enumerate() {
        let swing = if k % 2 == 0 { i.walk } else { -i.walk } * 0.10 * h;
        i.line(
            (x * h + swing * 0.4, 0.30 * h),
            (x * h - swing, 0.03 * h),
            0.062 * h,
            SEPIA,
        );
        i.disc(x * h - swing, 0.025 * h, 0.05 * h, SEPIA);
    }

    // Barrel, chest and tail.
    i.ellipse(0.0, top, 0.30 * h, 0.15 * h, SEPIA);
    i.ellipse(0.22 * h, top + 0.03 * h, 0.10 * h, 0.09 * h, SEPIA);
    i.line((-0.28 * h, top + 0.03 * h), (-0.41 * h, top - 0.14 * h), 0.05 * h, SEPIA);

    // Neck, head, mane.
    i.quad(
        [
            (0.18 * h, top + 0.03 * h),
            (0.30 * h, top + 0.03 * h),
            (0.40 * h, top + 0.28 * h),
            (0.29 * h, top + 0.31 * h),
        ],
        SEPIA,
    );
    i.quad(
        [
            (0.36 * h, top + 0.24 * h),
            (0.50 * h, top + 0.24 * h),
            (0.50 * h, top + 0.34 * h),
            (0.36 * h, top + 0.37 * h),
        ],
        SEPIA,
    );
    i.line((0.31 * h, top + 0.30 * h), (0.20 * h, top + 0.12 * h), 0.05 * h, trim);

    // Saddle cloth and rider.
    i.rect(0.0, top + 0.10 * h, 0.26 * h, 0.10 * h, fill);
    i.rect(-0.02 * h, top + 0.12 * h, 0.15 * h, 0.26 * h, SEPIA);
    i.disc(0.02 * h, top + 0.43 * h, 0.07 * h, SEPIA);
    i.rect(0.02 * h, top + 0.47 * h, 0.15 * h, 0.045 * h, trim);
    i.line((0.06 * h, top + 0.34 * h), (0.19 * h, top + 0.26 * h), 0.045 * h, SEPIA);
    i.disc(0.20 * h, top + 0.25 * h, 0.04 * h, SEPIA);

    // Lance: carried low across the horse's shoulder, shortened for archers.
    let reach = if matches!(weapon, WeaponKind::Melee) { 1.0 } else { 0.55 };
    i.line(
        (-0.14 * h, top + 0.20 * h),
        (0.52 * h * reach, top + 0.30 * h),
        0.035 * h,
        trim,
    );
    i.tri(
        (0.52 * h * reach, top + 0.26 * h),
        (0.52 * h * reach, top + 0.34 * h),
        (0.60 * h * reach, top + 0.30 * h),
        trim,
    );
}

fn draw_behemoth(i: &Ink, h: f32, fill: Color, trim: Color) {
    let bob = i.bob * 1.5;

    // Stump legs and hip cloth.
    i.rect(-0.16 * h, 0.0, 0.16 * h, 0.26 * h, SEPIA);
    i.rect(0.06 * h, 0.0, 0.16 * h, 0.26 * h, SEPIA);
    i.rect(0.0, 0.22 * h, 0.44 * h, 0.09 * h, fill);

    // Hunched torso and shoulder hump.
    i.quad(
        [
            (-0.28 * h, 0.24 * h),
            (0.24 * h, 0.22 * h),
            (0.20 * h, 0.68 * h + bob),
            (-0.26 * h, 0.70 * h + bob),
        ],
        SEPIA,
    );
    i.disc(-0.06 * h, 0.72 * h + bob, 0.24 * h, SEPIA);
    i.quad(
        [
            (-0.12 * h, 0.34 * h),
            (0.14 * h, 0.36 * h),
            (0.10 * h, 0.58 * h + bob),
            (-0.10 * h, 0.58 * h + bob),
        ],
        fill,
    );

    // Low thrust head with tusks.
    i.disc(0.18 * h, 0.60 * h + bob, 0.12 * h, SEPIA);
    i.line((0.25 * h, 0.57 * h + bob), (0.35 * h, 0.65 * h + bob), 0.03 * h, trim);

    // Long arms with knuckles near the ground.
    i.line((-0.20 * h, 0.64 * h + bob), (-0.30 * h, 0.10 * h), 0.10 * h, SEPIA);
    i.line((0.16 * h, 0.60 * h + bob), (0.30 * h, 0.12 * h), 0.10 * h, SEPIA);
    i.disc(-0.31 * h, 0.09 * h, 0.08 * h, SEPIA);
    i.disc(0.31 * h, 0.09 * h, 0.08 * h, SEPIA);

    // Stone maul.
    i.line((0.30 * h, 0.09 * h), (0.47 * h, 0.46 * h), 0.05 * h, trim);
    i.disc(0.49 * h, 0.48 * h, 0.09 * h, trim);
}

fn draw_mage(i: &Ink, h: f32, fill: Color, trim: Color) {
    let bob = i.bob;

    // Robe: wide hem tapering to the shoulders.
    i.quad(
        [
            (-0.22 * h, 0.0),
            (0.22 * h, 0.0),
            (0.11 * h, 0.62 * h + bob),
            (-0.11 * h, 0.62 * h + bob),
        ],
        SEPIA,
    );
    i.quad(
        [
            (-0.13 * h, 0.0),
            (0.05 * h, 0.0),
            (0.03 * h, 0.56 * h + bob),
            (-0.07 * h, 0.56 * h + bob),
        ],
        fill,
    );
    i.rect(0.0, 0.42 * h + bob, 0.19 * h, 0.035 * h, trim);

    // Hood and the shadowed face.
    i.disc(0.0, 0.72 * h + bob, 0.115 * h, SEPIA);
    i.tri(
        (-0.08 * h, 0.76 * h + bob),
        (0.07 * h, 0.76 * h + bob),
        (0.02 * h, 0.94 * h + bob),
        SEPIA,
    );
    i.disc(0.03 * h, 0.71 * h + bob, 0.05 * h, ink_color(20, 16, 12));
    i.disc(0.02 * h, 0.72 * h + bob, 0.014 * h, trim);

    // Staff with a glowing orb.
    i.line((0.19 * h, 0.0), (0.25 * h, 0.96 * h + bob), 0.035 * h, SEPIA);
    i.disc(0.25 * h, 1.00 * h + bob, 0.09 * h, fade(trim, 0.35));
    i.disc(0.25 * h, 1.00 * h + bob, 0.055 * h, trim);
}

fn draw_siege(i: &Ink, h: f32, fill: Color, trim: Color) {
    let roll = (i.walk * 0.35).sin();

    // Base beam, wheels and spokes.
    i.rect(0.0, 0.10 * h, 0.90 * h, 0.07 * h, SEPIA);
    for wheel in [-0.26f32, 0.24] {
        i.disc(wheel * h, 0.11 * h, 0.14 * h, SEPIA);
        for k in 0..4 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4 + roll * 0.2;
            i.line(
                (wheel * h, 0.11 * h),
                (wheel * h + 0.10 * h * a.cos(), 0.11 * h + 0.10 * h * a.sin()),
                0.02 * h,
                trim,
            );
        }
        i.disc(wheel * h, 0.11 * h, 0.035 * h, trim);
    }

    // Engine frame and wound rope.
    i.quad(
        [
            (-0.30 * h, 0.17 * h),
            (0.30 * h, 0.17 * h),
            (0.22 * h, 0.52 * h),
            (-0.26 * h, 0.52 * h),
        ],
        SEPIA,
    );
    i.rect(0.0, 0.28 * h, 0.40 * h, 0.11 * h, fill);

    // Throwing arm, counterweight and sling cup.
    i.line((-0.22 * h, 0.46 * h), (0.34 * h, 0.86 * h), 0.06 * h, trim);
    i.rect(-0.32 * h, 0.44 * h, 0.18 * h, 0.14 * h, SEPIA);
    i.line((0.34 * h, 0.86 * h), (0.43 * h, 0.93 * h), 0.03 * h, SEPIA);
    i.disc(0.45 * h, 0.95 * h, 0.05 * h, trim);
}

fn draw_breacher(i: &Ink, h: f32, fill: Color, trim: Color) {
    let step = i.walk * 0.06 * h;

    // Two crew under the shaft, legs and torsos only; heads come last.
    for (k, x) in [-0.20f32, 0.06].iter().enumerate() {
        let s = if k == 0 { step } else { -step };
        i.rect(x * h + s, 0.0, 0.10 * h, 0.22 * h, SEPIA);
        i.rect((x + 0.03) * h, 0.20 * h, 0.15 * h, 0.24 * h, SEPIA);
    }

    // Ram log carried on both shoulders, with an iron head and hoop bands.
    i.quad(
        [
            (-0.30 * h, 0.42 * h),
            (0.46 * h, 0.44 * h),
            (0.46 * h, 0.56 * h),
            (-0.30 * h, 0.54 * h),
        ],
        SEPIA,
    );
    i.tri(
        (0.46 * h, 0.40 * h),
        (0.46 * h, 0.60 * h),
        (0.63 * h, 0.50 * h),
        trim,
    );
    i.line((-0.20 * h, 0.42 * h), (-0.20 * h, 0.54 * h), 0.03 * h, trim);
    i.line((0.14 * h, 0.43 * h), (0.14 * h, 0.55 * h), 0.03 * h, trim);
    i.line((-0.14 * h, 0.40 * h), (-0.09 * h, 0.50 * h), 0.025 * h, fill);
    i.line((0.16 * h, 0.42 * h), (0.21 * h, 0.52 * h), 0.025 * h, fill);

    // Crew heads and helmet bands above the ram.
    for (k, x) in [-0.11f32, 0.15].iter().enumerate() {
        let s = if k == 0 { step } else { -step };
        i.disc(x * h + s, 0.60 * h, 0.065 * h, SEPIA);
        i.rect(x * h + s, 0.63 * h, 0.13 * h, 0.035 * h, fill);
    }
}

/// Stylized ink-silhouette soldier, anchored at its feet `(x, y)` in logical
/// space. `facing` `+1` looks right, any negative value mirrors the drawing.
/// Heights stay in 26–40 px (Behemoth/Siege up to 52) so 8-lane formations
/// still read at a glance.
pub fn draw_unit_fallback(
    role: UnitRole,
    weapon: WeaponKind,
    color: Color,
    accent: Color,
    x: f32,
    y: f32,
    facing: f32,
    scale: f32,
    walk_phase: f32,
    attack_lunge: f32,
    hit_flash: f32,
    dying_alpha: f32,
) {
    let alpha = dying_alpha.clamp(0.0, 1.0);
    if alpha <= 0.002 {
        return;
    }
    let lunge = attack_lunge.clamp(0.0, 1.0);
    let ink = Ink {
        x,
        y,
        facing: if facing < 0.0 { -1.0 } else { 1.0 },
        scale: scale.max(0.05),
        tilt: -0.20 * lunge,
        push: 2.5 * lunge,
        alpha,
        flash: hit_flash.clamp(0.0, 1.0),
        walk: walk_phase.sin(),
        bob: walk_phase.sin() * 1.2,
    };

    match role {
        UnitRole::Infantry => humanoid(&ink, 30.0, color, accent, weapon, 0.17, true),
        UnitRole::Skirmisher => {
            humanoid(&ink, 27.0, color, accent, weapon, 0.13, false);
            let h: f32 = 27.0;
            ink.line((0.28 * h, 0.46 * h), (0.44 * h, 0.96 * h), 0.032 * h, accent);
            ink.tri(
                (0.42 * h, 0.92 * h),
                (0.47 * h, 0.99 * h),
                (0.40 * h, 1.01 * h),
                accent,
            );
        }
        UnitRole::Archer => {
            humanoid(&ink, 29.0, color, accent, weapon, 0.0, false);
            let h: f32 = 29.0;
            let (cx, cy, r) = (0.30 * h, 0.54 * h, 0.24 * h);
            let (a0, a1) = (-64.0f32.to_radians(), 64.0f32.to_radians());
            ink.arc(cx, cy, r, a0.to_degrees(), a1.to_degrees(), 6, 0.032 * h, accent);
            ink.line(
                (cx + r * a0.cos(), cy + r * a0.sin()),
                (cx + r * a1.cos(), cy + r * a1.sin()),
                0.016 * h,
                SEPIA,
            );
            // Nocked arrow along the bow's centre line.
            ink.line((0.16 * h, cy), (0.46 * h, cy), 0.022 * h, SEPIA);
            ink.tri(
                (0.44 * h, cy - 0.035 * h),
                (0.44 * h, cy + 0.035 * h),
                (0.51 * h, cy),
                accent,
            );
        }
        UnitRole::Reach => {
            humanoid(&ink, 30.0, color, accent, weapon, 0.12, false);
            let h: f32 = 30.0;
            ink.line((0.30 * h, 0.40 * h), (1.06 * h, 0.56 * h), 0.028 * h, accent);
            ink.line((-0.18 * h, 0.30 * h), (0.30 * h, 0.40 * h), 0.026 * h, accent);
            ink.tri(
                (1.04 * h, 0.52 * h),
                (1.04 * h, 0.60 * h),
                (1.13 * h, 0.56 * h),
                accent,
            );
        }
        UnitRole::Cavalry => draw_cavalry(&ink, 36.0, color, accent, weapon),
        UnitRole::Tank => {
            humanoid(&ink, 33.0, color, accent, weapon, 0.0, false);
            let h: f32 = 33.0;
            ink.quad(
                [
                    (0.10 * h, 0.02 * h),
                    (0.26 * h, 0.06 * h),
                    (0.26 * h, 0.76 * h),
                    (0.09 * h, 0.80 * h),
                ],
                accent,
            );
            ink.quad(
                [
                    (0.13 * h, 0.08 * h),
                    (0.23 * h, 0.11 * h),
                    (0.23 * h, 0.71 * h),
                    (0.12 * h, 0.74 * h),
                ],
                color,
            );
            ink.line((0.18 * h, 0.14 * h), (0.18 * h, 0.68 * h), 0.025 * h, accent);
            ink.line((0.13 * h, 0.42 * h), (0.24 * h, 0.40 * h), 0.025 * h, accent);
        }
        UnitRole::Behemoth => draw_behemoth(&ink, 52.0, color, accent),
        UnitRole::Mage => draw_mage(&ink, 32.0, color, accent),
        UnitRole::Siege => draw_siege(&ink, 52.0, color, accent),
        UnitRole::Breacher => draw_breacher(&ink, 46.0, color, accent),
    }
}

// ---------------------------------------------------------------------------
// Biome backdrop fallback
// ---------------------------------------------------------------------------

struct BiomePalette {
    sky_top: Color,
    sky_low: Color,
    field: Color,
    lane: Color,
    far: Color,
    accent: Color,
    mote: Color,
}

fn biome_palette(biome: &str) -> BiomePalette {
    match biome {
        "whispering_canopy" => BiomePalette {
            sky_top: ink_color(232, 236, 214),
            sky_low: ink_color(178, 196, 150),
            field: ink_color(108, 122, 86),
            lane: fade(ink_color(28, 44, 26), 0.12),
            far: ink_color(46, 62, 44),
            accent: GOLD,
            mote: ink_color(206, 224, 168),
        },
        "frostbite_gorge" => BiomePalette {
            sky_top: ink_color(232, 241, 246),
            sky_low: ink_color(186, 209, 222),
            field: ink_color(198, 214, 222),
            lane: fade(ink_color(52, 74, 92), 0.10),
            far: ink_color(96, 118, 134),
            accent: ink_color(143, 182, 200),
            mote: ink_color(250, 252, 255),
        },
        "basalt_bridge" => BiomePalette {
            sky_top: ink_color(242, 228, 202),
            sky_low: ink_color(214, 178, 126),
            field: ink_color(168, 132, 92),
            lane: fade(ink_color(58, 40, 24), 0.10),
            far: ink_color(78, 56, 38),
            accent: ink_color(208, 138, 69),
            mote: ink_color(240, 196, 140),
        },
        "marrowfen_marsh" => BiomePalette {
            sky_top: ink_color(228, 230, 212),
            sky_low: ink_color(184, 196, 180),
            field: ink_color(120, 132, 118),
            lane: fade(ink_color(34, 54, 46), 0.12),
            far: ink_color(62, 76, 68),
            accent: ink_color(127, 168, 149),
            mote: ink_color(176, 208, 190),
        },
        "obsidian_gate" => BiomePalette {
            sky_top: ink_color(38, 30, 28),
            sky_low: ink_color(86, 56, 44),
            field: ink_color(124, 110, 98),
            lane: fade(ink_color(20, 14, 12), 0.14),
            far: ink_color(28, 20, 18),
            accent: ink_color(210, 87, 30),
            mote: ink_color(232, 132, 56),
        },
        // "sunlit_causeway" and any unknown id.
        _ => BiomePalette {
            sky_top: ink_color(242, 230, 206),
            sky_low: ink_color(226, 192, 122),
            field: ink_color(198, 184, 132),
            lane: fade(ink_color(60, 46, 28), 0.09),
            far: ink_color(112, 92, 58),
            accent: GOLD,
            mote: ink_color(250, 226, 160),
        },
    }
}

fn horizon(biome: &str, p: &BiomePalette, base: f32) {
    match biome {
        "whispering_canopy" => {
            for k in 0..13 {
                let x = 46.0 + k as f32 * 98.0 + ((k * 37) % 21) as f32;
                let h = 78.0 + ((k * 29) % 44) as f32;
                draw_rectangle(x, base - h, 6.0, h, p.far);
                draw_circle(
                    x + 3.0,
                    base - h - 8.0,
                    20.0 + (k % 3) as f32 * 9.0,
                    fade(p.far, 0.96),
                );
            }
        }
        "frostbite_gorge" => {
            for k in 0..9 {
                let x = -40.0 + k as f32 * 165.0;
                let h = 104.0 + ((k * 53) % 76) as f32;
                draw_triangle(
                    vec2(x - 118.0, base),
                    vec2(x + 118.0, base),
                    vec2(x + 22.0, base - h),
                    p.far,
                );
                draw_triangle(
                    vec2(x + 22.0, base - h),
                    vec2(x + 58.0, base - h * 0.62),
                    vec2(x + 46.0, base - h * 0.70),
                    fade(VELLUM, 0.55),
                );
            }
            // Enclosing cliff walls that frame the gorge.
            draw_triangle(vec2(0.0, 0.0), vec2(126.0, 0.0), vec2(0.0, base), fade(p.far, 0.96));
            draw_triangle(
                vec2(VIEW_W, 0.0),
                vec2(VIEW_W - 126.0, 0.0),
                vec2(VIEW_W, base),
                fade(p.far, 0.96),
            );
        }
        "basalt_bridge" => {
            for k in 0..7 {
                let x = 30.0 + k as f32 * 205.0;
                let h = 86.0 + ((k * 41) % 58) as f32;
                draw_triangle(
                    vec2(x - 130.0, base),
                    vec2(x + 130.0, base),
                    vec2(x, base - h),
                    p.far,
                );
            }
            // A stone span across the middle distance.
            draw_rectangle(300.0, base - 54.0, 680.0, 12.0, p.far);
            for k in 0..4 {
                let x = 340.0 + k as f32 * 180.0;
                draw_rectangle(x, base - 42.0, 16.0, 42.0, p.far);
                draw_triangle(
                    vec2(x - 2.0, base - 42.0),
                    vec2(x + 62.0, base - 42.0),
                    vec2(x + 30.0, base - 74.0),
                    p.far,
                );
            }
        }
        "marrowfen_marsh" => {
            for k in 0..11 {
                let x = 30.0 + k as f32 * 118.0 + ((k * 47) % 29) as f32;
                let h = 70.0 + ((k * 31) % 36) as f32;
                draw_line(x, base, x, base - h, 4.0, p.far);
                draw_line(x, base - h * 0.62, x - 22.0, base - h * 0.92, 3.0, p.far);
                draw_line(x, base - h * 0.76, x + 26.0, base - h * 1.02, 3.0, p.far);
            }
            draw_rectangle(0.0, base - 26.0, VIEW_W, 26.0, fade(p.sky_low, 0.45));
        }
        "obsidian_gate" => {
            for k in 0..8 {
                let x = 60.0 + k as f32 * 175.0;
                let h = 92.0 + ((k * 43) % 62) as f32;
                draw_rectangle(x, base - h, 34.0, h, p.far);
                draw_triangle(
                    vec2(x - 8.0, base - h),
                    vec2(x + 42.0, base - h),
                    vec2(x + 17.0, base - h - 34.0),
                    p.far,
                );
                draw_rectangle(x + 12.0, base - h * 0.55, 8.0, 16.0, p.accent);
            }
            // Central gate: keep, arch and a smouldering portal.
            draw_rectangle(552.0, base - 132.0, 176.0, 132.0, p.far);
            draw_triangle(
                vec2(540.0, base - 132.0),
                vec2(740.0, base - 132.0),
                vec2(640.0, base - 182.0),
                p.far,
            );
            draw_rectangle(556.0, base - 138.0, 20.0, 46.0, p.far);
            draw_rectangle(704.0, base - 138.0, 20.0, 46.0, p.far);
            draw_circle(640.0, base - 30.0, 34.0, fade(p.accent, 0.35));
            draw_rectangle(608.0, base - 62.0, 64.0, 62.0, fade(p.accent, 0.45));
            draw_triangle(
                vec2(608.0, base - 62.0),
                vec2(672.0, base - 62.0),
                vec2(640.0, base - 92.0),
                fade(p.accent, 0.45),
            );
            draw_circle(960.0, base - 58.0, 46.0, fade(p.accent, 0.20));
        }
        // "sunlit_causeway" and any unknown id.
        _ => {
            for k in 0..8 {
                let x = 20.0 + k as f32 * 178.0;
                let h = 58.0 + ((k * 39) % 34) as f32;
                draw_triangle(
                    vec2(x - 130.0, base),
                    vec2(x + 130.0, base),
                    vec2(x + 40.0, base - h),
                    p.far,
                );
            }
            // Distant keep wall with crenellations.
            draw_rectangle(760.0, base - 62.0, 380.0, 62.0, p.far);
            for k in 0..6 {
                draw_rectangle(766.0 + k as f32 * 62.0, base - 76.0, 30.0, 16.0, p.far);
            }
            draw_rectangle(920.0, base - 118.0, 44.0, 60.0, p.far);
            draw_triangle(
                vec2(914.0, base - 118.0),
                vec2(970.0, base - 118.0),
                vec2(942.0, base - 152.0),
                p.far,
            );
            // Cypress accents.
            for k in 0..6 {
                let x = 130.0 + k as f32 * 92.0;
                draw_triangle(
                    vec2(x - 13.0, base),
                    vec2(x + 13.0, base),
                    vec2(x, base - 62.0 - (k % 2) as f32 * 14.0),
                    fade(p.far, 0.92),
                );
                draw_rectangle(x - 2.0, base - 10.0, 4.0, 10.0, p.far);
            }
        }
    }
}

fn camp_banner(x: f32, base_y: f32, flag: Color, time: f32, phase: f32, dir: f32) {
    let top = base_y - 104.0;
    draw_line(x, base_y + 6.0, x, top, 3.0, fade(SEPIA, 0.9));
    draw_circle(x, top - 5.0, 4.5, GOLD);

    // Ragged flag: four strips, each waving out of phase.
    for k in 0..4 {
        let t = k as f32;
        let wave = (time * 2.1 + phase + t * 0.7).sin() * 5.0;
        let y = top + 4.0 + t * 9.5;
        let x0 = if dir > 0.0 { x } else { x - 48.0 };
        draw_rectangle(x0, y + wave, 48.0, 9.0, fade(flag, 0.94));
        draw_rectangle(x0, y + wave, 48.0, 2.0, fade(VELLUM, 0.22));
    }
    // Swallowtail tip.
    let tip = (time * 2.1 + phase).sin() * 4.0;
    let end = if dir > 0.0 { x + 48.0 } else { x - 48.0 };
    draw_triangle(
        vec2(end, top + 4.0 + tip),
        vec2(end, top + 42.0 + tip),
        vec2(end + 16.0 * dir, top + 22.0 + tip),
        fade(flag, 0.94),
    );
}

/// Full-viewport procedural biome backdrop: parchment sky, 8 lane strips,
/// horizon silhouettes and camp banners. Stands in for a missing
/// `assets/backgrounds/<biome>.png`.
pub fn draw_backdrop_fallback(biome: &str, time: f32) {
    let p = biome_palette(biome);

    // Sky: ten graded bands down to the horizon line at FIELD_Y_MIN.
    let bands = 10;
    let band_h = FIELD_Y_MIN / bands as f32;
    for i in 0..bands {
        let t = i as f32 / (bands - 1) as f32;
        draw_rectangle(
            0.0,
            i as f32 * band_h,
            VIEW_W,
            band_h + 0.5,
            mix(p.sky_top, p.sky_low, t),
        );
    }

    // Sun / moon disc low over the horizon, occluded by the skyline.
    draw_circle(1080.0, FIELD_Y_MIN * 0.62, 30.0, fade(VELLUM, 0.35));
    draw_circle(1080.0, FIELD_Y_MIN * 0.62, 22.0, fade(VELLUM, 0.45));

    horizon(biome, &p, FIELD_Y_MIN + 2.0);

    // Arena field between the lane bounds.
    let field_top = FIELD_Y_MIN;
    let field_h = FIELD_Y_MAX - FIELD_Y_MIN;
    draw_rectangle(0.0, field_top, VIEW_W, field_h, p.field);

    // Lane strips and hairlines.
    for lane in 0..8 {
        let y = field_top + lane as f32 * LANE_H;
        if lane % 2 == 1 {
            draw_rectangle(0.0, y, VIEW_W, LANE_H, p.lane);
        }
        draw_rectangle(0.0, y, VIEW_W, 1.0, fade(SEPIA, 0.14));
    }
    draw_rectangle(0.0, FIELD_Y_MAX - 1.0, VIEW_W, 1.0, fade(SEPIA, 0.35));

    // Ground band, camp shadows and biome-specific floor detail.
    draw_rectangle(0.0, FIELD_Y_MAX, VIEW_W, VIEW_H - FIELD_Y_MAX, mix(p.field, SEPIA, 0.28));
    for side in [0.0f32, 1.0] {
        let cx = 60.0 + side * 1160.0;
        draw_circle(cx, 652.0, 44.0, fade(SEPIA, 0.10));
    }
    if biome == "obsidian_gate" {
        for k in 0..14 {
            let x = 90.0 + k as f32 * 88.0;
            let y = 190.0 + ((k * 67) % 400) as f32;
            draw_line(x, y, x + 26.0, y + 8.0, 2.0, fade(p.accent, 0.30));
            draw_line(x + 16.0, y + 8.0, x + 24.0, y + 2.0, 1.5, fade(p.accent, 0.22));
        }
    }

    // Drifting motes.
    for k in 0..26 {
        let seed = k as f32;
        let speed = 6.0 + (seed * 7.3).sin().abs() * 16.0;
        let x = ((seed * 137.0 + time * speed) % (VIEW_W + 80.0)) - 40.0;
        let y = 150.0 + (seed * 53.0).sin().abs() * 450.0 + (time * 0.6 + seed).sin() * 6.0;
        let r = 1.0 + (seed * 3.7).sin().abs() * 1.4;
        draw_circle(x, y, r, fade(p.mote, 0.45));
    }

    // Camp banners: left crimson, right gold.
    camp_banner(60.0, 620.0, CRIMSON, time, 0.0, 1.0);
    camp_banner(1220.0, 620.0, GOLD, time, 1.7, -1.0);

    // Ink vignette top and bottom.
    for k in 0..4 {
        let a = 0.10 - k as f32 * 0.022;
        draw_rectangle(0.0, k as f32 * 5.0, VIEW_W, 6.0, fade(SEPIA, a));
        draw_rectangle(
            0.0,
            VIEW_H - 6.0 - k as f32 * 5.0,
            VIEW_W,
            6.0,
            fade(SEPIA, a),
        );
    }
}
