//! Enemy ships and their movement AI.
//!
//! A port of `Enemy::processDirectionAlgorithm` and friends. Each step an
//! enemy:
//! 1. picks a direction with its own behaviour (unless it is busy steering
//!    away from another enemy),
//! 2. lets "avoid the closest enemy" override that,
//! 3. lets "turn back from the wall" override both,
//! 4. moves that way and fires forwards whenever its cooldown allows.

use macroquad::math::{vec2, Vec2};

use super::direction::Direction;
use super::player::clamp_ship;
use super::rng::Rng;
use super::shot::{Shot, ShotOwner};
use crate::config::*;

/// Movement behaviours. The C++ code called them algorithms A-D; B and C were
/// two copies of the same random walk and are merged here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Behavior {
    /// Algorithm A: approach the player but hold off at
    /// [`ENEMY_STALK_DISTANCE`]; wander randomly once that close.
    Stalker,
    /// Algorithms B and C: a new random direction every
    /// [`ENEMY_RANDOM_MOVE_TIME`].
    Wanderer,
    /// Algorithm D: head straight for the player.
    Hunter,
}

/// What an enemy needs to know about another enemy to steer clear of it.
#[derive(Debug, Clone, Copy)]
pub struct Neighbor {
    pub pos: Vec2,
    pub facing: Direction,
}

#[derive(Debug, Clone)]
pub struct Enemy {
    pub behavior: Behavior,
    pub spawn: Vec2,
    pub pos: Vec2,
    pub prev_pos: Vec2,
    pub facing: Direction,
    /// `Some(t)` while destroyed: seconds since it was hit. Destroyed enemies
    /// stay where they are, blink, cannot hurt the player, and come back after
    /// [`ENEMY_RESPAWN_TIME`].
    pub down_for: Option<f32>,
    velocity: Vec2,
    since_last_shot: f32,
    since_axis_switch: f32,
    since_random_move: f32,
    /// Steering away from another enemy; the behaviour is paused meanwhile.
    avoiding: bool,
}

impl Enemy {
    pub fn new(behavior: Behavior, spawn: Vec2) -> Self {
        Enemy {
            behavior,
            spawn,
            pos: spawn,
            prev_pos: spawn,
            facing: Direction::Up,
            down_for: None,
            velocity: Vec2::ZERO,
            // First shot one cooldown after the round starts.
            since_last_shot: 0.0,
            // Allowed to choose a horizontal heading immediately.
            since_axis_switch: ENEMY_AXIS_SWITCH_TIME,
            since_random_move: 0.0,
            avoiding: false,
        }
    }

    pub fn is_alive(&self) -> bool {
        self.down_for.is_none()
    }

    /// Puts the enemy back at its spawn point, alive, as on a restart.
    pub fn reset(&mut self) {
        *self = Enemy::new(self.behavior, self.spawn);
    }

    pub fn destroy(&mut self) {
        self.down_for = Some(0.0);
        self.velocity = Vec2::ZERO;
    }

    /// One AI step. Returns the shot fired this step, if any.
    pub fn think(
        &mut self,
        dt: f32,
        speed: f32,
        player_pos: Vec2,
        neighbors: &[Neighbor],
        rng: &mut Rng,
    ) -> Option<Shot> {
        if let Some(t) = self.down_for.as_mut() {
            *t += dt;
            if *t >= ENEMY_RESPAWN_TIME {
                self.down_for = None;
            }
            self.velocity = Vec2::ZERO;
            return None;
        }

        self.since_last_shot += dt;
        self.since_axis_switch += dt;
        self.since_random_move += dt;

        if !self.avoiding {
            self.run_behavior(player_pos, rng);
        }
        let mut heading = self.avoid_neighbors(neighbors);
        if let Some(away_from_wall) = self.wall_escape() {
            heading = away_from_wall;
        }

        self.facing = heading;
        self.velocity = heading.unit() * speed;

        if self.since_last_shot >= ENEMY_SHOT_COOLDOWN {
            self.since_last_shot = 0.0;
            return Some(Shot::fired_by(self.pos, self.facing, ShotOwner::Enemy));
        }
        None
    }

    pub fn integrate(&mut self, dt: f32) {
        self.prev_pos = self.pos;
        self.pos = clamp_ship(self.pos + self.velocity * dt);
    }

    fn run_behavior(&mut self, player_pos: Vec2, rng: &mut Rng) {
        match self.behavior {
            Behavior::Stalker => {
                let to_player = player_pos - self.pos;
                let distance = to_player.length();
                if distance < ENEMY_STALK_DISTANCE {
                    self.wander(rng);
                } else {
                    // Aim for the point ENEMY_STALK_DISTANCE short of the player.
                    let target = player_pos - to_player / distance * ENEMY_STALK_DISTANCE;
                    self.steer_towards(target);
                }
            }
            Behavior::Wanderer => self.wander(rng),
            Behavior::Hunter => {
                let to_player = player_pos - self.pos;
                let distance = to_player.length();
                if distance > f32::EPSILON {
                    // The C++ code aimed one pixel short of the player.
                    self.steer_towards(player_pos - to_player / distance);
                }
            }
        }
    }

    /// Moves along the dominant axis towards `target`. Vertical corrections
    /// happen immediately, horizontal ones at most every
    /// [`ENEMY_AXIS_SWITCH_TIME`], which gives the chasers their staircase
    /// paths (and the player a chance to dodge).
    fn steer_towards(&mut self, target: Vec2) {
        let delta = target - self.pos;
        if delta.x.abs() > delta.y.abs() {
            if self.since_axis_switch >= ENEMY_AXIS_SWITCH_TIME {
                self.since_axis_switch = 0.0;
                self.facing = if delta.x > 0.0 { Direction::Right } else { Direction::Left };
            }
        } else {
            self.facing = if delta.y > 0.0 { Direction::Down } else { Direction::Up };
        }
    }

    fn wander(&mut self, rng: &mut Rng) {
        if self.since_random_move >= ENEMY_RANDOM_MOVE_TIME {
            self.since_random_move = 0.0;
            self.facing = Direction::ALL[rng.below(4) as usize];
        }
    }

    /// `Enemy::getBestDirectionToAvoidEnemies`: if the closest other enemy
    /// is nearer than [`ENEMY_AVOID_DISTANCE`], sidestep perpendicular to the
    /// way it is moving, away from it; keep doing so until it is
    /// [`ENEMY_SAFE_DISTANCE`] away. Otherwise keep the current heading.
    fn avoid_neighbors(&mut self, neighbors: &[Neighbor]) -> Direction {
        let closest = neighbors.iter().map(|n| (n, n.pos.distance(self.pos))).min_by(|a, b| a.1.total_cmp(&b.1));

        let Some((other, distance)) = closest else {
            self.avoiding = false;
            return self.facing;
        };

        if distance >= ENEMY_AVOID_DISTANCE {
            if distance > ENEMY_SAFE_DISTANCE {
                self.avoiding = false;
            }
            return self.facing;
        }

        self.avoiding = true;
        let d = other.pos - self.pos;
        let vertical = other.facing.is_vertical();
        // Same quadrant table as the C++ code. It left `d.x == 0 && d.y > 0`
        // unhandled (undefined behaviour: no return value); that case is
        // treated as "other is below and to the right" here.
        if d.y > 0.0 {
            // Other enemy is below.
            match (d.x >= 0.0, vertical) {
                (true, true) => Direction::Left,
                (false, true) => Direction::Right,
                (_, false) => Direction::Up,
            }
        } else {
            // Other enemy is above or level.
            match (d.x <= 0.0, vertical) {
                (true, true) => Direction::Right,
                (false, true) => Direction::Left,
                (_, false) => Direction::Down,
            }
        }
    }

    /// Turn back when within [`ENEMY_WALL_MARGIN`] of a wall.
    ///
    /// The C++ version checked fixed thresholds (45 and 555) against a centre
    /// that is clamped to 36..540 / 36..528, so the right and bottom checks
    /// could never fire; it also froze enemies that got "stuck" avoiding each
    /// other near a wall, sometimes for the rest of the game. Here the
    /// margins are symmetric and enemies always keep moving.
    fn wall_escape(&self) -> Option<Direction> {
        let p = self.pos;
        if p.x < SHIP_MIN_X + ENEMY_WALL_MARGIN {
            Some(Direction::Right)
        } else if p.x > SHIP_MAX_X - ENEMY_WALL_MARGIN {
            Some(Direction::Left)
        } else if p.y < SHIP_MIN_Y + ENEMY_WALL_MARGIN {
            Some(Direction::Down)
        } else if p.y > SHIP_MAX_Y - ENEMY_WALL_MARGIN {
            Some(Direction::Up)
        } else {
            None
        }
    }
}

/// The four enemies of a round, at their spawn points (`BrickShooter::init`).
pub fn initial_enemies() -> Vec<Enemy> {
    vec![
        Enemy::new(Behavior::Wanderer, vec2(ENEMY_SPAWN_NEAR, ENEMY_SPAWN_NEAR)),
        Enemy::new(Behavior::Stalker, vec2(ENEMY_SPAWN_NEAR, ENEMY_SPAWN_FAR_Y)),
        Enemy::new(Behavior::Hunter, vec2(ENEMY_SPAWN_FAR_X, ENEMY_SPAWN_NEAR)),
        Enemy::new(Behavior::Wanderer, vec2(ENEMY_SPAWN_FAR_X, ENEMY_SPAWN_FAR_Y)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(e: &mut Enemy, player: Vec2, neighbors: &[Neighbor], rng: &mut Rng) -> Option<Shot> {
        let shot = e.think(FIXED_DT, ENEMY_BASE_SPEED, player, neighbors, rng);
        e.integrate(FIXED_DT);
        shot
    }

    #[test]
    fn hunter_closes_in_on_the_player() {
        let mut rng = Rng::new(1);
        let mut e = Enemy::new(Behavior::Hunter, vec2(100.0, 100.0));
        let player = vec2(400.0, 400.0);
        let start = e.pos.distance(player);
        for _ in 0..600 {
            step(&mut e, player, &[], &mut rng);
        }
        assert!(e.pos.distance(player) < start - 100.0);
    }

    #[test]
    fn stalker_holds_its_distance() {
        let mut rng = Rng::new(1);
        let mut e = Enemy::new(Behavior::Stalker, vec2(300.0, 100.0));
        let player = vec2(300.0, 400.0);
        for _ in 0..60 * 20 {
            step(&mut e, player, &[], &mut rng);
        }
        // It wanders randomly once inside the stalking radius, so allow slack.
        assert!(e.pos.distance(player) > ENEMY_STALK_DISTANCE * 0.5);
    }

    #[test]
    fn fires_once_per_cooldown() {
        let mut rng = Rng::new(3);
        let mut e = Enemy::new(Behavior::Wanderer, vec2(300.0, 300.0));
        let shots = (0..(60.0 * 3.5) as usize).filter_map(|_| step(&mut e, vec2(0.0, 0.0), &[], &mut rng)).count();
        assert_eq!(shots, 3);
    }

    #[test]
    fn turns_back_from_every_wall() {
        let mut rng = Rng::new(5);
        for (pos, expected) in [
            (vec2(SHIP_MIN_X, 300.0), Direction::Right),
            (vec2(SHIP_MAX_X, 300.0), Direction::Left),
            (vec2(300.0, SHIP_MIN_Y), Direction::Down),
            (vec2(300.0, SHIP_MAX_Y), Direction::Up),
        ] {
            let mut e = Enemy::new(Behavior::Wanderer, pos);
            step(&mut e, vec2(0.0, 0.0), &[], &mut rng);
            assert_eq!(e.facing, expected, "at {pos:?}");
            assert_ne!(e.pos, pos, "must not freeze against the wall");
        }
    }

    #[test]
    fn sidesteps_a_close_neighbor_until_safe() {
        let mut rng = Rng::new(9);
        let mut e = Enemy::new(Behavior::Hunter, vec2(300.0, 300.0));
        // Neighbour just below-right, moving vertically: sidestep left.
        let n = Neighbor { pos: vec2(320.0, 350.0), facing: Direction::Down };
        step(&mut e, vec2(500.0, 500.0), &[n], &mut rng);
        assert_eq!(e.facing, Direction::Left);
        // Between the two thresholds it keeps its heading instead of chasing.
        let n = Neighbor { pos: e.pos + vec2(0.0, 120.0), facing: Direction::Down };
        step(&mut e, vec2(500.0, 500.0), &[n], &mut rng);
        assert_eq!(e.facing, Direction::Left);
    }

    #[test]
    fn destroyed_enemy_waits_then_respawns_in_place() {
        let mut rng = Rng::new(1);
        let mut e = Enemy::new(Behavior::Hunter, vec2(300.0, 300.0));
        e.destroy();
        let pos = e.pos;
        let steps = (ENEMY_RESPAWN_TIME / FIXED_DT).round() as usize - 1;
        for _ in 0..steps {
            assert!(step(&mut e, vec2(0.0, 0.0), &[], &mut rng).is_none());
            assert!(!e.is_alive());
        }
        assert_eq!(e.pos, pos);
        step(&mut e, vec2(0.0, 0.0), &[], &mut rng);
        step(&mut e, vec2(0.0, 0.0), &[], &mut rng);
        assert!(e.is_alive());
    }
}
