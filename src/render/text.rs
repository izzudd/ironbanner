//! Crisp DPI-aware 13px-grid-snapped typography using macroquad's built-in
//! `ProggyClean.ttf` font so the woodcut/storybook aesthetic stays sharp on
//! Retina and large external displays.

use macroquad::prelude::*;

/// Kept for startup call-site compatibility; `ProggyClean` is built into macroquad.
pub fn init_fonts() {}

fn supersample(size: f32) -> (u16, f32) {
    let dpi_boost = (screen_height() / crate::sim::VIEW_H).clamp(2.0, 4.0);
    let target = (size * dpi_boost).max(26.0);
    let mult = (target / 13.0).round().clamp(2.0, 8.0) as u16;
    let raster = mult * 13;
    let scale = size / raster as f32;
    (raster, scale)
}

pub fn draw_text_crisp(text: &str, x: f32, y: f32, size: f32, color: Color) {
    let (raster, scale) = supersample(size);
    draw_text_ex(
        text,
        x.round(),
        y.round(),
        TextParams {
            font: None,
            font_size: raster,
            font_scale: scale,
            color,
            ..Default::default()
        },
    );
}

pub fn draw_text_bold(text: &str, x: f32, y: f32, size: f32, color: Color) {
    let (raster, scale) = supersample(size);
    let bx = x.round();
    let by = y.round();
    let params = TextParams {
        font: None,
        font_size: raster,
        font_scale: scale,
        color,
        ..Default::default()
    };
    draw_text_ex(text, bx, by, params.clone());
    let bold_dx = (size * 0.045).clamp(0.55, 1.35);
    draw_text_ex(text, bx + bold_dx, by, params);
}

pub fn measure_text_crisp(text: &str, size: f32) -> TextDimensions {
    let (raster, scale) = supersample(size);
    measure_text(text, None, raster, scale)
}

pub fn measure_text_bold(text: &str, size: f32) -> TextDimensions {
    let (raster, scale) = supersample(size);
    measure_text(text, None, raster, scale)
}
