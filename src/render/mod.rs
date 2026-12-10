pub mod assets;
pub mod battlefield;
pub mod hud;
pub mod screens;
pub mod text;
pub mod vfx;

use macroquad::prelude::*;

use crate::sim::{VIEW_H, VIEW_W};

/// Parchment UI palette (SPEC §7.1).
pub const VELLUM: Color = Color::new(0.949, 0.902, 0.808, 1.0); // #F2E6CE
pub const SEPIA: Color = Color::new(0.169, 0.129, 0.094, 1.0); // #2B2118
pub const GOLD: Color = Color::new(0.788, 0.604, 0.231, 1.0); // #C99A3B
pub const CRIMSON: Color = Color::new(0.478, 0.141, 0.118, 1.0); // #7A241E
/// High-contrast gold & forest text variants (>= 5.4:1 on VELLUM).
pub const GOLD_TEXT: Color = Color::new(0.490, 0.341, 0.051, 1.0); // #7D570D
pub const FOREST_TEXT: Color = Color::new(0.120, 0.380, 0.160, 1.0);

/// Letterboxed logical-1280×720 camera. Call `begin()` before drawing the
/// game, `end()` after; `mouse()` returns logical-space cursor coordinates.
pub struct GameCamera {
    camera: Camera2D,
    scale: f32,
    off_x: f32,
    off_y: f32,
}

/// Build a letterboxed `Camera2D` + `(scale, off_x, off_y)` for `screen_w × screen_h`.
/// Note: `macroquad::Camera2D::matrix()` applies `invert_y = -1.0` when rendering
/// to the screen, so `zoom.y` must be positive for `y = 0` to map to the top edge.
fn build_camera(w: f32, h: f32) -> (Camera2D, f32, f32, f32) {
    let scale = (w / VIEW_W).min(h / VIEW_H);
    let off_x = (w - VIEW_W * scale) * 0.5;
    let off_y = (h - VIEW_H * scale) * 0.5;
    let camera = Camera2D {
        target: vec2(VIEW_W * 0.5, VIEW_H * 0.5),
        zoom: vec2(scale * 2.0 / w, scale * 2.0 / h),
        offset: vec2(0.0, 0.0),
        ..Default::default()
    };
    (camera, scale, off_x, off_y)
}

impl GameCamera {
    pub fn new() -> Self {
        let (camera, scale, off_x, off_y) = build_camera(VIEW_W, VIEW_H);
        Self { camera, scale, off_x, off_y }
    }

    /// Recompute letterboxing for the current window size.
    pub fn update(&mut self) {
        let (camera, scale, off_x, off_y) = build_camera(screen_width(), screen_height());
        self.camera = camera;
        self.scale = scale;
        self.off_x = off_x;
        self.off_y = off_y;
    }

    pub fn begin(&self) {
        self.begin_with_shake(0.0, 0.0);
    }

    pub fn begin_with_shake(&self, shake_x: f32, shake_y: f32) {
        // Clear the whole window to sepia so letterbox bars match the ink frame.
        clear_background(SEPIA);
        self.set_shaken(shake_x, shake_y);
    }

    /// Switch to the steady logical camera without clearing the framebuffer.
    pub fn set_steady(&self) {
        set_camera(&self.camera);
    }

    /// Switch to a shaken logical camera without clearing the framebuffer.
    pub fn set_shaken(&self, shake_x: f32, shake_y: f32) {
        let cam = Camera2D {
            target: self.camera.target + vec2(-shake_x, -shake_y),
            zoom: self.camera.zoom,
            offset: self.camera.offset,
            ..Default::default()
        };
        set_camera(&cam);
    }

    pub fn end(&self) {
        set_default_camera();
    }

    /// Logical-space mouse position (clamped to the viewport).
    pub fn mouse(&self) -> Vec2 {
        let (mx, my) = mouse_position();
        vec2(
            ((mx - self.off_x) / self.scale).clamp(0.0, VIEW_W),
            ((my - self.off_y) / self.scale).clamp(0.0, VIEW_H),
        )
    }
}

impl Default for GameCamera {
    fn default() -> Self {
        Self::new()
    }
}

/// Convert faction RGB bytes to a macroquad Color.
pub fn rgb(c: [u8; 3]) -> Color {
    Color::new(c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 1.0)
}

/// Alpha-composite `fg` over opaque `bg`.
pub fn composite_over(fg: Color, bg: Color) -> Color {
    let a = fg.a.clamp(0.0, 1.0);
    Color::new(
        fg.r * a + bg.r * (1.0 - a),
        fg.g * a + bg.g * (1.0 - a),
        fg.b * a + bg.b * (1.0 - a),
        1.0,
    )
}

fn linearize_channel(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG 2.1 relative luminance.
pub fn relative_luminance(c: Color) -> f32 {
    0.2126 * linearize_channel(c.r)
        + 0.7152 * linearize_channel(c.g)
        + 0.0722 * linearize_channel(c.b)
}

/// WCAG 2.1 contrast ratio between `fg` (composited over `bg`) and `bg`.
pub fn contrast_ratio(fg: Color, bg: Color) -> f32 {
    let fg_eff = if fg.a < 1.0 { composite_over(fg, bg) } else { fg };
    let l1 = relative_luminance(fg_eff);
    let l2 = relative_luminance(bg);
    let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

/// Adjust `fg` toward `SEPIA` (on light `bg`) or `VELLUM` (on dark `bg`) until
/// it meets `min_ratio`.
pub fn readable_on(fg: Color, bg: Color, min_ratio: f32) -> Color {
    if contrast_ratio(fg, bg) >= min_ratio {
        return fg;
    }
    let target = if relative_luminance(bg) > 0.35 { SEPIA } else { VELLUM };
    for step in 1..=20 {
        let t = step as f32 / 20.0;
        let cand = Color::new(
            fg.r + (target.r - fg.r) * t,
            fg.g + (target.g - fg.g) * t,
            fg.b + (target.b - fg.b) * t,
            1.0,
        );
        if contrast_ratio(cand, bg) >= min_ratio {
            return cand;
        }
    }
    target
}

/// Faction color tuned to >= 5.0:1 contrast on `VELLUM` parchment (switching
/// pale primary colors like Ashen Covenant to their accent hue).
pub fn faction_text_color(fac: &crate::data::FactionDef) -> Color {
    let primary = rgb(fac.color);
    let base = if relative_luminance(primary) > 0.55 {
        rgb(fac.accent)
    } else {
        primary
    };
    readable_on(base, VELLUM, 5.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_maps_top_left_to_ndc_top_left() {
        let (cam, _, _, _) = build_camera(1280.0, 720.0);
        let mat = cam.matrix();
        let tl = mat.transform_point3(vec3(0.0, 0.0, 0.0));
        let br = mat.transform_point3(vec3(1280.0, 720.0, 0.0));
        assert!((tl.x - (-1.0)).abs() < 1e-4 && (tl.y - 1.0).abs() < 1e-4, "tl={tl:?}");
        assert!((br.x - 1.0).abs() < 1e-4 && (br.y - (-1.0)).abs() < 1e-4, "br={br:?}");
    }

    #[test]
    fn camera_letterboxes_ultrawide() {
        let (cam, scale, off_x, off_y) = build_camera(2560.0, 720.0);
        assert!((scale - 1.0).abs() < 1e-4);
        assert!((off_x - 640.0).abs() < 1e-4 && off_y.abs() < 1e-4);
        let mat = cam.matrix();
        let tl = mat.transform_point3(vec3(0.0, 0.0, 0.0));
        let br = mat.transform_point3(vec3(1280.0, 720.0, 0.0));
        assert!((tl.x - (-0.5)).abs() < 1e-4 && (tl.y - 1.0).abs() < 1e-4, "tl={tl:?}");
        assert!((br.x - 0.5).abs() < 1e-4 && (br.y - (-1.0)).abs() < 1e-4, "br={br:?}");
    }
}
