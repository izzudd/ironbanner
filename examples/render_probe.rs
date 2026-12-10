//! Visual probe for the procedural ink fallbacks and texture loader.
//!
//! Run with: `cargo run --example render_probe`
//!
//! Prints which texture keys resolved from `assets/`, draws the biome backdrop
//! fallback plus one fallback silhouette per unit role, and exits on its own
//! after 120 frames so it can run unattended.
//!
//! Note: macroquad is built with the `audio` feature, so the window only comes
//! up on a host with a working CoreAudio output device (`afplay` is a quick
//! check); otherwise macroquad's audio init aborts before the first frame.

use ironbanner::data::faction::{UnitRole, WeaponKind};
use ironbanner::render::assets::{draw_backdrop_fallback, draw_unit_fallback, AssetStore};
use ironbanner::render::{GameCamera, CRIMSON, GOLD};
use macroquad::prelude::*;

const ROLES: [(UnitRole, WeaponKind, &str); 10] = [
    (UnitRole::Infantry, WeaponKind::Melee, "Infantry"),
    (UnitRole::Skirmisher, WeaponKind::Melee, "Skirmisher"),
    (UnitRole::Archer, WeaponKind::Ranged, "Archer"),
    (UnitRole::Reach, WeaponKind::Melee, "Reach"),
    (UnitRole::Cavalry, WeaponKind::Melee, "Cavalry"),
    (UnitRole::Tank, WeaponKind::Melee, "Tank"),
    (UnitRole::Behemoth, WeaponKind::Melee, "Behemoth"),
    (UnitRole::Mage, WeaponKind::Ranged, "Mage"),
    (UnitRole::Siege, WeaponKind::Siege, "Siege"),
    (UnitRole::Breacher, WeaponKind::Melee, "Breacher"),
];

fn window_conf() -> Conf {
    Conf {
        window_title: "render probe".to_owned(),
        window_width: 1280,
        window_height: 720,
        high_dpi: true,
        sample_count: 4,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let assets = AssetStore::load().await;

    let mut keys: Vec<String> = assets.textures.keys().cloned().collect();
    keys.sort();
    if keys.is_empty() {
        println!("loaded 0 textures: (none, using ink fallbacks)");
    } else {
        println!("loaded {} textures: {}", keys.len(), keys.join(", "));
    }

    let camera = GameCamera::new();
    let mut frame: u32 = 0;

    loop {
        let time = get_time() as f32;
        camera.begin();

        draw_backdrop_fallback("sunlit_causeway", time);

        for (k, (role, weapon, label)) in ROLES.iter().enumerate() {
            let col = k % 5;
            let row = k / 5;
            let x = 250.0 + col as f32 * 205.0;
            let y = 300.0 + row as f32 * 150.0;
            let facing = if (k / 5) % 2 == 0 { 1.0 } else { -1.0 };
            let fill = if k % 2 == 0 { CRIMSON } else { GOLD };
            let accent = if k % 2 == 0 { GOLD } else { CRIMSON };

            draw_unit_fallback(
                *role,
                *weapon,
                fill,
                accent,
                x,
                y,
                facing,
                1.7,
                time * 4.0 + k as f32,
                0.5 + 0.5 * (time * 2.0 + k as f32).sin(),
                0.0,
                1.0,
            );
            draw_text(label, x - 34.0, y + 18.0, 18.0, CRIMSON);
            draw_line(x - 30.0, y, x + 30.0, y, 1.0, CRIMSON);
        }

        draw_text(
            "IRONBANNER ink-fallback probe",
            380.0,
            90.0,
            30.0,
            ironbanner::render::SEPIA,
        );

        camera.end();
        next_frame().await;

        frame += 1;
        if frame >= 120 {
            println!("probe drew {} roles for {} frames, exiting", ROLES.len(), frame);
            std::process::exit(0);
        }
    }
}
