// Release builds on Windows are GUI applications: no console window.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! Brick Shooters II: a top-down spaceship shooter.

mod assets;
mod config;
mod game;
mod input;
mod render;

use macroquad::prelude::*;

use crate::game::{Game, GameEvent};
use crate::input::Input;

fn window_conf() -> Conf {
    Conf {
        window_title: "Brick Shooters II".to_owned(),
        window_width: config::CANVAS_WIDTH as i32,
        window_height: config::CANVAS_HEIGHT as i32,
        window_resizable: true,
        high_dpi: true,
        sample_count: 1,
        ..Default::default()
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let renderer_textures = assets::Textures::load();
    let font = assets::load_font();
    let audio = assets::Audio::load().await;
    let mut renderer = render::Renderer::new(renderer_textures, font);
    let mut input = Input::new();

    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x5EED);
    let mut game = Game::new(seed);
    let mut fullscreen = false;

    audio.start_music();

    loop {
        let frame = input.poll(game.phase());
        if frame.quit {
            break;
        }
        if frame.toggle_fullscreen {
            fullscreen = !fullscreen;
            set_fullscreen(fullscreen);
        }

        game.update(get_frame_time(), &frame.commands);

        let events: Vec<GameEvent> = game.drain_events().collect();
        for event in events {
            audio.on_event(event);
            match event {
                GameEvent::PlayerHit => input.rumble(0.6, 250),
                GameEvent::GameOver => input.rumble(1.0, 700),
                _ => {}
            }
        }

        renderer.draw(&game, &input);
        next_frame().await;
    }
}
