use macroquad::math::{vec2, Vec2};

use super::direction::Direction;
use super::shot::{Shot, ShotOwner};
use crate::config::*;

#[derive(Debug, Clone)]
pub struct Player {
    pub pos: Vec2,
    /// Position before the last movement step; collisions push ships back here.
    pub prev_pos: Vec2,
    pub facing: Direction,
    pub lives: u32,
    /// Seconds of invulnerability left after being hit (0 = can be hit).
    pub invulnerable_for: f32,
    velocity: Vec2,
    since_last_shot: f32,
}

/// What happened when the player was hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitOutcome {
    /// Still invulnerable from an earlier hit: nothing happened.
    Ignored,
    Damaged,
    Destroyed,
}

impl Player {
    pub fn new() -> Self {
        let start = vec2(PLAYER_START_X, PLAYER_START_Y);
        Player {
            pos: start,
            prev_pos: start,
            facing: Direction::Up,
            lives: PLAYER_LIVES,
            invulnerable_for: 0.0,
            velocity: Vec2::ZERO,
            // Ready to fire straight away.
            since_last_shot: PLAYER_SHOT_COOLDOWN,
        }
    }

    pub fn is_alive(&self) -> bool {
        self.lives > 0
    }

    pub fn is_invulnerable(&self) -> bool {
        self.invulnerable_for > 0.0
    }

    /// Applies one step of input: turn and move towards `movement`, and fire
    /// in the (possibly new) facing direction if `shoot` is held and the
    /// cooldown has passed.
    pub fn control(&mut self, dt: f32, movement: Option<Direction>, shoot: bool) -> Option<Shot> {
        self.since_last_shot += dt;
        self.velocity = match movement {
            Some(dir) => {
                self.facing = dir;
                dir.unit() * PLAYER_SPEED
            }
            None => Vec2::ZERO,
        };

        if shoot && self.since_last_shot >= PLAYER_SHOT_COOLDOWN {
            self.since_last_shot = 0.0;
            return Some(Shot::fired_by(self.pos, self.facing, ShotOwner::Player));
        }
        None
    }

    pub fn integrate(&mut self, dt: f32) {
        self.prev_pos = self.pos;
        self.pos = clamp_ship(self.pos + self.velocity * dt);
        if self.invulnerable_for > 0.0 {
            self.invulnerable_for = (self.invulnerable_for - dt).max(0.0);
        }
    }

    pub fn hit(&mut self, damage: u32) -> HitOutcome {
        if self.is_invulnerable() || !self.is_alive() {
            return HitOutcome::Ignored;
        }
        self.lives = self.lives.saturating_sub(damage);
        self.invulnerable_for = PLAYER_INVULNERABILITY;
        if self.is_alive() {
            HitOutcome::Damaged
        } else {
            HitOutcome::Destroyed
        }
    }
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

/// Keeps a ship's centre inside the playfield.
pub fn clamp_ship(p: Vec2) -> Vec2 {
    vec2(p.x.clamp(SHIP_MIN_X, SHIP_MAX_X), p.y.clamp(SHIP_MIN_Y, SHIP_MAX_Y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_at_player_speed_and_turns() {
        let mut p = Player::new();
        p.control(0.1, Some(Direction::Left), false);
        p.integrate(0.1);
        assert_eq!(p.facing, Direction::Left);
        assert!((p.pos.x - (PLAYER_START_X - PLAYER_SPEED * 0.1)).abs() < 1e-3);
        assert_eq!(p.prev_pos, vec2(PLAYER_START_X, PLAYER_START_Y));
    }

    #[test]
    fn stays_inside_playfield() {
        let mut p = Player::new();
        for _ in 0..600 {
            p.control(FIXED_DT, Some(Direction::Right), false);
            p.integrate(FIXED_DT);
        }
        assert_eq!(p.pos.x, SHIP_MAX_X);
    }

    #[test]
    fn shot_cooldown() {
        let mut p = Player::new();
        let shot = p.control(FIXED_DT, Some(Direction::Up), true).expect("first shot fires at once");
        assert_eq!(shot.pos, p.pos + vec2(0.0, -SHOT_SPAWN_OFFSET));
        // 0.2 s cooldown = 12 steps at 60 Hz: the next 11 are refused.
        for _ in 0..11 {
            assert!(p.control(FIXED_DT, None, true).is_none());
        }
        assert!(p.control(FIXED_DT * 1.01, None, true).is_some());
    }

    #[test]
    fn invulnerability_after_hit() {
        let mut p = Player::new();
        assert_eq!(p.hit(1), HitOutcome::Damaged);
        assert_eq!(p.hit(1), HitOutcome::Ignored);
        assert_eq!(p.lives, PLAYER_LIVES - 1);
        let steps = (PLAYER_INVULNERABILITY / FIXED_DT).ceil() as usize + 1;
        for _ in 0..steps {
            p.integrate(FIXED_DT);
        }
        assert!(!p.is_invulnerable());
        assert_eq!(p.hit(1), HitOutcome::Damaged);
        p.invulnerable_for = 0.0;
        assert_eq!(p.hit(1), HitOutcome::Destroyed);
        assert!(!p.is_alive());
    }
}
