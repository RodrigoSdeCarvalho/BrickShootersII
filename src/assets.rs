//! Sprites, sounds and the font, embedded into the executable.
//!
//! Embedding means the game is a single self-contained binary on both Linux
//! and Windows: no working-directory or install-path assumptions (the C++
//! version had to locate its `assets/` folder next to the executable via
//! `/proc/self/exe` or `GetModuleFileName`).

use macroquad::audio::{load_sound_from_bytes, play_sound, stop_sound, PlaySoundParams, Sound};
use macroquad::prelude::*;

use crate::game::{GameEvent, ShotOwner};

/// Gain applied to every sound. The audio backend mixes by plain summation
/// with no limiter, and the music is mastered to 0 dBFS, so at full volume
/// every hit sound on top of it clipped (about 0.2% of samples in a simulated
/// session, all audible as crackle on hits). Halving everything keeps the
/// original balance and leaves the loudest overlaps at about -0.7 dBFS.
const MASTER_VOLUME: f32 = 0.5;

macro_rules! asset {
    ($path:literal) => {
        include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/", $path))
    };
}

pub struct Textures {
    pub maze: Texture2D,
    pub player: Texture2D,
    pub enemy: Texture2D,
    pub shot: Texture2D,
}

impl Textures {
    pub fn load() -> Self {
        let tex = |bytes: &[u8]| {
            let t = Texture2D::from_file_with_format(bytes, Some(ImageFormat::Png));
            // Blocky pixel-art ships: keep edges sharp, like SFML's default.
            t.set_filter(FilterMode::Nearest);
            t
        };
        Textures {
            maze: tex(asset!("sprites/maze/screen.png")),
            player: tex(asset!("sprites/space_ships/space_ship1.png")),
            enemy: tex(asset!("sprites/space_ships/enemy_space_ship1.png")),
            shot: tex(asset!("sprites/space_ships/shot.png")),
        }
    }
}

pub fn load_font() -> Option<Font> {
    match load_ttf_font_from_bytes(asset!("fonts/arial.ttf")) {
        Ok(font) => Some(font),
        Err(e) => {
            eprintln!("font: {e:?}; falling back to the built-in font");
            None
        }
    }
}

/// Sound effects and background music. Missing audio (no output device, a
/// decode error) degrades to silence rather than stopping the game.
pub struct Audio {
    music: Option<Sound>,
    shot: Option<Sound>,
    hit: Option<Sound>,
    game_over: Option<Sound>,
    level_up: Option<Sound>,
    restart: Option<Sound>,
}

impl Audio {
    pub async fn load() -> Self {
        async fn sound(name: &str, bytes: &[u8]) -> Option<Sound> {
            match load_sound_from_bytes(bytes).await {
                Ok(s) => Some(s),
                Err(e) => {
                    eprintln!("audio: could not load {name}: {e:?}");
                    None
                }
            }
        }
        Audio {
            music: sound("background.ogg", asset!("sounds/background.ogg")).await,
            shot: sound("shot.wav", asset!("sounds/shot.wav")).await,
            hit: sound("hit.wav", asset!("sounds/hit.wav")).await,
            game_over: sound("gameOver.wav", asset!("sounds/gameOver.wav")).await,
            level_up: sound("levelUp.wav", asset!("sounds/levelUp.wav")).await,
            restart: sound("restart.wav", asset!("sounds/restart.wav")).await,
        }
    }

    pub fn start_music(&self) {
        if let Some(music) = &self.music {
            play_sound(music, PlaySoundParams { looped: true, volume: MASTER_VOLUME });
        }
    }

    pub fn on_event(&self, event: GameEvent) {
        let sound = match event {
            GameEvent::ShotFired(ShotOwner::Player | ShotOwner::Enemy) => &self.shot,
            GameEvent::EnemyDestroyed | GameEvent::PlayerHit => &self.hit,
            GameEvent::GameOver => &self.game_over,
            GameEvent::LevelUp => &self.level_up,
            GameEvent::Restarted => &self.restart,
        };
        if let Some(sound) = sound {
            // SFML gave each effect a single voice, so a new shot restarted
            // the shot sound instead of stacking on top of it. Keep that:
            // stacking 5 player + 4 enemy shots per second is just noise.
            stop_sound(sound);
            play_sound(sound, PlaySoundParams { looped: false, volume: MASTER_VOLUME });
        }
    }
}
