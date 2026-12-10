#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

use ironbanner::app::App;
use ironbanner::audio::AudioSystem;
use ironbanner::data::GameData;
use ironbanner::render::assets::AssetStore;
use ironbanner::render::GameCamera;
use macroquad::prelude::*;

fn window_conf() -> Conf {
    Conf {
        window_title: "IRONBANNER: Call to War".to_owned(),
        window_width: 1280,
        window_height: 720,
        high_dpi: true,
        sample_count: 4,
        window_resizable: true,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    #[cfg(target_arch = "wasm32")]
    let data = GameData::load_embedded().expect("embedded RON data must load and validate");
    #[cfg(not(target_arch = "wasm32"))]
    let data = GameData::load_from_dir(Path::new("assets/data"))
        .expect("assets/data/*.ron must load and validate");

    ironbanner::render::text::init_fonts();
    let mut camera = GameCamera::new();
    let assets = AssetStore::load_with_loading_screen(&mut camera).await;
    let audio = AudioSystem::load().await;
    let mut app = App::new(data, assets, audio);

    loop {
        camera.update();
        let dt = get_frame_time();
        let mouse = camera.mouse();

        camera.begin();
        app.update_and_draw(&camera, dt, mouse);
        camera.end();

        if app.quit_requested {
            break;
        }
        next_frame().await;
    }
}
