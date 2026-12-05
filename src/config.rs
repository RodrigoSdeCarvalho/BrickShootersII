//! Game constants.
//!
//! Values come straight from the original C++ `Config`, `Player`, `Enemy` and
//! `Shot` statics. Times are in seconds (the C++ code used milliseconds for
//! most clocks), distances in pixels of the 814x560 logical canvas, speeds in
//! pixels per second.

/// Logical canvas size. The window can be resized or made fullscreen; the
/// canvas is scaled to fit with letterboxing.
pub const CANVAS_WIDTH: f32 = 814.0;
pub const CANVAS_HEIGHT: f32 = 560.0;

/// X coordinate of the vertical line that separates the playfield from the
/// score panel (`Config::infoAreaWidth`).
pub const INFO_AREA_X: f32 = 569.0;

/// The maze sprite (543x373) is drawn at 1.5x, which covers the canvas.
pub const MAZE_SCALE: f32 = 1.5;

/// Fixed simulation step. The C++ version advanced every entity once per
/// rendered frame at a 60 FPS cap; a fixed step keeps that behaviour while
/// making it independent of the monitor refresh rate.
pub const FIXED_DT: f32 = 1.0 / 60.0;
/// Upper bound on simulated time per rendered frame, so a long stall (window
/// drag, breakpoint) does not make everything jump.
pub const MAX_FRAME_DT: f32 = 0.25;

// --- Ships -----------------------------------------------------------------

/// Player and enemy ships are 96x96 sprites drawn at half size.
pub const SHIP_SIZE: f32 = 48.0;

/// Range allowed for a ship's centre. These are the clamps the C++
/// `handleOutOfBounds` applied (`x - 0.75*size >= 0`, `x + 1.25*size <= 600`,
/// `y + 1.5*size <= 600`), written out as plain bounds.
pub const SHIP_MIN_X: f32 = SHIP_SIZE * 0.75; // 36
pub const SHIP_MAX_X: f32 = 600.0 - SHIP_SIZE * 1.25; // 540
pub const SHIP_MIN_Y: f32 = SHIP_SIZE * 0.75; // 36
pub const SHIP_MAX_Y: f32 = 600.0 - SHIP_SIZE * 1.5; // 528

/// Distance in front of a ship at which its shots spawn.
pub const SHOT_SPAWN_OFFSET: f32 = 40.0;

// --- Player ----------------------------------------------------------------

pub const PLAYER_SPEED: f32 = 250.0;
pub const PLAYER_SHOT_COOLDOWN: f32 = 0.2;
pub const PLAYER_INVULNERABILITY: f32 = 3.0;
pub const PLAYER_LIVES: u32 = 3;
pub const PLAYER_START_X: f32 = 600.0 / 2.0;
pub const PLAYER_START_Y: f32 = 600.0 / 2.0;

// --- Enemies ---------------------------------------------------------------

/// Enemy speed on level 1; every level adds [`ENEMY_SPEED_STEP`].
pub const ENEMY_BASE_SPEED: f32 = 25.0;
pub const ENEMY_SPEED_STEP: f32 = 25.0;
pub const ENEMY_SHOT_COOLDOWN: f32 = 1.0;
/// How long a destroyed enemy stays down before it comes back.
pub const ENEMY_RESPAWN_TIME: f32 = 2.0;
/// Chasing enemies re-evaluate a horizontal move at most this often.
pub const ENEMY_AXIS_SWITCH_TIME: f32 = 1.0;
/// Wandering enemies pick a new random direction this often.
pub const ENEMY_RANDOM_MOVE_TIME: f32 = 1.0;
/// Closer than this to another enemy, an enemy steers away from it...
pub const ENEMY_AVOID_DISTANCE: f32 = 100.0;
/// ...and keeps steering until it is at least this far away.
pub const ENEMY_SAFE_DISTANCE: f32 = 150.0;
/// The "keep distance" enemy tries to stay this far from the player.
pub const ENEMY_STALK_DISTANCE: f32 = 100.0;
/// Within this distance of a wall an enemy turns back towards the middle.
pub const ENEMY_WALL_MARGIN: f32 = 9.0;

pub const ENEMIES_PER_LEVEL: u32 = 4;
pub const MAX_LEVEL: u32 = 3;
pub const SCORE_PER_KILL: u32 = 100;

/// Enemy spawn points (sprite centres), as in `BrickShooter::init`.
pub const ENEMY_SPAWN_NEAR: f32 = 100.0;
pub const ENEMY_SPAWN_FAR_X: f32 = 600.0 - 100.0 - SHIP_SIZE; // 452
pub const ENEMY_SPAWN_FAR_Y: f32 = 600.0 - 100.0 - 2.0 * SHIP_SIZE; // 404

// --- Shots -----------------------------------------------------------------

/// 28x28 sprite drawn at half size.
pub const SHOT_SIZE: f32 = 14.0;
/// Twice the player's speed (`Shot::speedFactor`).
pub const SHOT_SPEED: f32 = PLAYER_SPEED * 2.0;
/// A shot is removed once its centre leaves this box. The C++ code used the
/// 600x600 nominal area, which let shots fly over the score panel and below
/// the bottom of the 560 px window; this is the visible playfield instead.
pub const SHOT_MIN_X: f32 = SHOT_SIZE;
pub const SHOT_MAX_X: f32 = INFO_AREA_X - SHOT_SIZE;
pub const SHOT_MIN_Y: f32 = SHOT_SIZE;
pub const SHOT_MAX_Y: f32 = CANVAS_HEIGHT - SHOT_SIZE;

// --- Presentation ----------------------------------------------------------

/// Blink rate of an invulnerable player or a destroyed enemy. The C++ code
/// skipped drawing on alternate ~20 ms windows, which at 60 FPS meant
/// roughly every other frame.
pub const BLINK_HZ: f32 = 15.0;
