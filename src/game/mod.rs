//! Platform-independent game simulation.
//!
//! Nothing in here touches the window, audio or input devices, so it runs
//! (and is unit tested) headless. The front end feeds it [`Commands`] and a
//! frame time, and gets back [`GameEvent`]s to turn into sound and rumble.
//!
//! ## From cooperative threads to one loop
//!
//! The C++ version ran every entity on its own user-level thread (ucontext)
//! under a cooperative round-robin scheduler: window, player, keyboard,
//! collision handler and one thread per enemy, each doing one iteration of
//! its `run()` loop and then `Thread::yield()`ing. Only the window thread
//! blocked (on the 60 FPS frame limiter), so in practice every thread ran
//! exactly once per frame, in a fixed order, with no preemption. A single
//! loop that calls each "thread body" once per step in that same order is
//! therefore an exact model of the old program, minus the context switches
//! and the semaphores, which were only needed to satisfy the threading
//! library. That is what [`Game::step`] is.

mod direction;
mod enemy;
mod player;
mod rng;
mod shot;

pub use direction::Direction;
pub use enemy::Enemy;
pub use player::{HitOutcome, Player};
pub use rng::Rng;
pub use shot::{Shot, ShotOwner};

use enemy::Neighbor;
use macroquad::math::Vec2;

use crate::config::*;

/// Player intent for one frame, already merged from keyboard and gamepads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Commands {
    /// Held movement direction. Ships only move along one axis at a time.
    pub movement: Option<Direction>,
    /// Fire button held.
    pub shoot: bool,
    /// Pause toggle pressed this frame.
    pub pause: bool,
    /// Restart pressed this frame.
    pub restart: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Playing,
    Paused,
    GameOver,
}

/// Things the front end should react to (sound effects, rumble).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameEvent {
    ShotFired(ShotOwner),
    EnemyDestroyed,
    PlayerHit,
    GameOver,
    LevelUp,
    Restarted,
}

#[derive(Debug, Clone)]
pub struct Game {
    pub player: Player,
    pub enemies: Vec<Enemy>,
    pub shots: Vec<Shot>,
    pub score: u32,
    /// Shown as "Speed" in the score panel: enemies get faster each level.
    pub level: u32,
    kills_this_level: u32,
    enemy_speed: f32,
    phase: Phase,
    rng: Rng,
    events: Vec<GameEvent>,
    accumulator: f32,
    /// Simulated seconds, used for blinking.
    clock: f32,
}

impl Game {
    pub fn new(seed: u64) -> Self {
        Game {
            player: Player::new(),
            enemies: enemy::initial_enemies(),
            shots: Vec::new(),
            score: 0,
            level: 1,
            kills_this_level: 0,
            enemy_speed: ENEMY_BASE_SPEED,
            phase: Phase::Playing,
            rng: Rng::new(seed),
            events: Vec::new(),
            accumulator: 0.0,
            clock: 0.0,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn lives(&self) -> u32 {
        self.player.lives
    }

    /// Takes the events produced since the last call.
    pub fn drain_events(&mut self) -> std::vec::Drain<'_, GameEvent> {
        self.events.drain(..)
    }

    /// Advances the game by one rendered frame: handles the one-shot
    /// commands (pause, restart), then runs as many fixed steps as
    /// `frame_dt` covers.
    pub fn update(&mut self, frame_dt: f32, commands: &Commands) {
        // Same rules as KeyboardHandler::run: no pausing on the game-over
        // screen, no restarting while paused.
        if commands.pause && self.phase != Phase::GameOver {
            self.phase = match self.phase {
                Phase::Paused => Phase::Playing,
                _ => Phase::Paused,
            };
        } else if commands.restart && self.phase != Phase::Paused {
            self.restart();
        }

        self.accumulator += frame_dt.clamp(0.0, MAX_FRAME_DT);
        while self.accumulator >= FIXED_DT {
            self.accumulator -= FIXED_DT;
            if self.phase == Phase::Playing {
                self.step(FIXED_DT, commands);
            }
        }
    }

    /// One fixed simulation step.
    pub fn step(&mut self, dt: f32, commands: &Commands) {
        self.clock += dt;

        // Player thread: react to input.
        if self.player.is_alive() {
            if let Some(shot) = self.player.control(dt, commands.movement, commands.shoot) {
                self.fire(shot);
            }
        }

        // Enemy threads: choose a heading, maybe fire.
        let player_pos = self.player.pos;
        for i in 0..self.enemies.len() {
            let neighbors: Vec<Neighbor> = self
                .enemies
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != i)
                .map(|(_, e)| Neighbor { pos: e.pos, facing: e.facing })
                .collect();
            let speed = self.enemy_speed;
            if let Some(shot) = self.enemies[i].think(dt, speed, player_pos, &neighbors, &mut self.rng) {
                self.fire(shot);
            }
        }

        // Window thread: move everything.
        if self.player.is_alive() {
            self.player.integrate(dt);
        }
        for enemy in &mut self.enemies {
            enemy.integrate(dt);
        }
        for shot in &mut self.shots {
            shot.integrate(dt);
        }

        // Collision thread.
        self.handle_collisions();
        self.shots.retain(|s| !s.spent);
    }

    fn fire(&mut self, shot: Shot) {
        self.events.push(GameEvent::ShotFired(shot.owner));
        self.shots.push(shot);
    }

    fn handle_collisions(&mut self) {
        self.player_vs_enemies();
        self.shots_vs_shots();
        for i in 0..self.shots.len() {
            if self.shots[i].spent {
                continue;
            }
            match self.shots[i].owner {
                ShotOwner::Player => self.player_shot_vs_enemies(i),
                ShotOwner::Enemy => self.enemy_shot_vs_ships(i),
            }
        }
    }

    /// Ships bump into each other: both go back to where they were, and the
    /// player takes damage unless the enemy is already destroyed.
    fn player_vs_enemies(&mut self) {
        for i in 0..self.enemies.len() {
            if !self.player.is_alive() {
                return;
            }
            let enemy = &mut self.enemies[i];
            if overlaps(self.player.pos, SHIP_SIZE, enemy.pos, SHIP_SIZE) {
                self.player.pos = self.player.prev_pos;
                enemy.pos = enemy.prev_pos;
                if enemy.is_alive() {
                    self.damage_player();
                }
            }
        }
    }

    /// Shots that meet cancel each other out.
    fn shots_vs_shots(&mut self) {
        for i in 0..self.shots.len() {
            for j in (i + 1)..self.shots.len() {
                if overlaps(self.shots[i].pos, SHOT_SIZE, self.shots[j].pos, SHOT_SIZE) {
                    self.shots[i].spent = true;
                    self.shots[j].spent = true;
                }
            }
        }
    }

    fn player_shot_vs_enemies(&mut self, shot: usize) {
        let pos = self.shots[shot].pos;
        // Every enemy under the shot is checked, so one shot can take out two
        // overlapping enemies, as in the original.
        for i in 0..self.enemies.len() {
            if !overlaps(pos, SHOT_SIZE, self.enemies[i].pos, SHIP_SIZE) {
                continue;
            }
            self.shots[shot].spent = true;
            if self.enemies[i].is_alive() {
                self.enemies[i].destroy();
                self.events.push(GameEvent::EnemyDestroyed);
                self.score += SCORE_PER_KILL;
                self.kills_this_level += 1;
                if self.kills_this_level == ENEMIES_PER_LEVEL && self.level < MAX_LEVEL {
                    self.level += 1;
                    self.kills_this_level = 0;
                    self.enemy_speed += ENEMY_SPEED_STEP;
                    self.events.push(GameEvent::LevelUp);
                }
            }
        }
    }

    /// Enemy shots hurt the player and are absorbed by other enemies
    /// (no friendly fire).
    fn enemy_shot_vs_ships(&mut self, shot: usize) {
        let pos = self.shots[shot].pos;
        if self.player.is_alive() && overlaps(pos, SHOT_SIZE, self.player.pos, SHIP_SIZE) {
            self.shots[shot].spent = true;
            self.damage_player();
        }
        if self.enemies.iter().any(|e| overlaps(pos, SHOT_SIZE, e.pos, SHIP_SIZE)) {
            self.shots[shot].spent = true;
        }
    }

    fn damage_player(&mut self) {
        match self.player.hit(1) {
            HitOutcome::Ignored => {}
            HitOutcome::Damaged => self.events.push(GameEvent::PlayerHit),
            HitOutcome::Destroyed => {
                self.events.push(GameEvent::PlayerHit);
                self.events.push(GameEvent::GameOver);
                self.phase = Phase::GameOver;
            }
        }
    }

    /// `BrickShooter::restart`: fresh player, enemies back at their spawn
    /// points, no shots, score/level/speed reset.
    pub fn restart(&mut self) {
        self.player = Player::new();
        for enemy in &mut self.enemies {
            enemy.reset();
        }
        self.shots.clear();
        self.score = 0;
        self.level = 1;
        self.kills_this_level = 0;
        self.enemy_speed = ENEMY_BASE_SPEED;
        self.phase = Phase::Playing;
        self.events.push(GameEvent::Restarted);
    }

    /// Whether the player sprite is visible this frame (it blinks while
    /// invulnerable).
    pub fn player_visible(&self) -> bool {
        self.player.is_alive() && (!self.player.is_invulnerable() || blink_on(self.clock))
    }

    /// Whether an enemy sprite is visible this frame (destroyed enemies blink).
    pub fn enemy_visible(&self, enemy: &Enemy) -> bool {
        enemy.is_alive() || blink_on(self.clock)
    }
}

fn blink_on(t: f32) -> bool {
    ((t * BLINK_HZ * 2.0) as u64).is_multiple_of(2)
}

/// All collidables are treated as circles whose diameter is the sprite size,
/// as `CollisionHandler::hasCollided` did.
fn overlaps(a: Vec2, size_a: f32, b: Vec2, size_b: f32) -> bool {
    a.distance(b) < (size_a + size_b) / 2.0
}

#[cfg(test)]
mod tests {
    use super::enemy::Behavior;
    use super::*;
    use macroquad::math::vec2;

    fn idle() -> Commands {
        Commands::default()
    }

    /// A game with the enemies parked far away so they do not interfere.
    fn quiet_game() -> Game {
        let mut g = Game::new(1);
        g.enemies.clear();
        g
    }

    #[test]
    fn pause_freezes_and_resumes() {
        let mut g = Game::new(1);
        g.update(0.5, &idle());
        let snapshot = g.enemies.iter().map(|e| e.pos).collect::<Vec<_>>();
        g.update(FIXED_DT, &Commands { pause: true, ..idle() });
        assert_eq!(g.phase(), Phase::Paused);
        g.update(1.0, &idle());
        // The pausing frame's step is not simulated; nothing moved while paused.
        assert_eq!(g.enemies.iter().map(|e| e.pos).collect::<Vec<_>>(), snapshot);
        // Restart is ignored while paused.
        g.update(FIXED_DT, &Commands { restart: true, ..idle() });
        assert_eq!(g.phase(), Phase::Paused);
        g.update(FIXED_DT, &Commands { pause: true, ..idle() });
        assert_eq!(g.phase(), Phase::Playing);
    }

    #[test]
    fn player_shot_destroys_enemy_and_scores() {
        let mut g = quiet_game();
        g.enemies.push(Enemy::new(Behavior::Wanderer, vec2(PLAYER_START_X, PLAYER_START_Y - 150.0)));
        g.update(FIXED_DT, &Commands { shoot: true, ..idle() });
        for _ in 0..30 {
            g.update(FIXED_DT, &idle());
        }
        assert!(!g.enemies[0].is_alive());
        assert_eq!(g.score, SCORE_PER_KILL);
        let events: Vec<_> = g.drain_events().collect();
        assert!(events.contains(&GameEvent::ShotFired(ShotOwner::Player)));
        assert!(events.contains(&GameEvent::EnemyDestroyed));
    }

    #[test]
    fn shots_cancel_each_other() {
        let mut g = quiet_game();
        g.shots.push(Shot::fired_by(vec2(100.0, 300.0), Direction::Right, ShotOwner::Player));
        g.shots.push(Shot::fired_by(vec2(300.0, 300.0), Direction::Left, ShotOwner::Enemy));
        for _ in 0..30 {
            g.step(FIXED_DT, &idle());
        }
        assert!(g.shots.is_empty());
        assert_eq!(g.lives(), PLAYER_LIVES);
    }

    #[test]
    fn enemy_shots_hurt_but_do_not_friendly_fire() {
        let mut g = quiet_game();
        g.enemies.push(Enemy::new(Behavior::Wanderer, vec2(100.0, 450.0)));
        let shot = Shot::fired_by(vec2(100.0, 300.0), Direction::Down, ShotOwner::Enemy);
        g.shots.push(shot);
        for _ in 0..30 {
            g.step(FIXED_DT, &idle());
        }
        assert!(g.enemies[0].is_alive());

        let p = g.player.pos;
        g.shots.push(Shot::fired_by(p - vec2(0.0, 100.0), Direction::Down, ShotOwner::Enemy));
        for _ in 0..30 {
            g.step(FIXED_DT, &idle());
        }
        assert_eq!(g.lives(), PLAYER_LIVES - 1);
        assert!(g.player.is_invulnerable());
    }

    #[test]
    fn ramming_an_enemy_costs_a_life_and_bounces() {
        let mut g = quiet_game();
        let p = g.player.pos;
        g.enemies.push(Enemy::new(Behavior::Wanderer, p + vec2(SHIP_SIZE + 2.0, 0.0)));
        for _ in 0..10 {
            g.step(FIXED_DT, &Commands { movement: Some(Direction::Right), ..idle() });
        }
        assert_eq!(g.lives(), PLAYER_LIVES - 1);
        assert!(g.player.pos.distance(g.enemies[0].pos) >= SHIP_SIZE - 5.0);
    }

    #[test]
    fn four_kills_level_up_until_max_level() {
        let mut g = quiet_game();
        let p = g.player.pos;
        g.enemies.push(Enemy::new(Behavior::Wanderer, p - vec2(0.0, 120.0)));
        let mut kills = 0;
        while kills < ENEMIES_PER_LEVEL * (MAX_LEVEL + 1) {
            g.enemies[0].reset();
            g.enemies[0].pos = g.player.pos - vec2(0.0, 120.0);
            g.player.facing = Direction::Up;
            g.update(FIXED_DT, &Commands { shoot: true, ..idle() });
            for _ in 0..20 {
                g.update(FIXED_DT, &idle());
            }
            assert!(!g.enemies[0].is_alive());
            kills += 1;
            let expected_level = (1 + kills / ENEMIES_PER_LEVEL).min(MAX_LEVEL);
            assert_eq!(g.level, expected_level, "after {kills} kills");
        }
        assert_eq!(g.enemy_speed, ENEMY_BASE_SPEED + ENEMY_SPEED_STEP * (MAX_LEVEL - 1) as f32);
        assert_eq!(g.score, kills * SCORE_PER_KILL);
    }

    #[test]
    fn game_over_then_restart() {
        let mut g = Game::new(1);
        for _ in 0..PLAYER_LIVES {
            g.player.invulnerable_for = 0.0;
            g.damage_player();
        }
        assert_eq!(g.phase(), Phase::GameOver);
        assert!(g.drain_events().any(|e| e == GameEvent::GameOver));
        // Pausing is not allowed on the game-over screen.
        g.update(FIXED_DT, &Commands { pause: true, ..idle() });
        assert_eq!(g.phase(), Phase::GameOver);

        g.score = 1200;
        // Zero-length frame: restart without simulating a step afterwards.
        g.update(0.0, &Commands { restart: true, ..idle() });
        assert_eq!(g.phase(), Phase::Playing);
        assert_eq!((g.score, g.level, g.lives()), (0, 1, PLAYER_LIVES));
        assert!(g.shots.is_empty());
        assert_eq!(g.enemies.len(), 4);
        assert!(g.enemies.iter().all(|e| e.is_alive() && e.pos == e.spawn));
    }

    #[test]
    fn long_simulation_keeps_invariants() {
        // Let the AI fight a player who just spins and shoots for ten minutes
        // of game time, restarting on game over. Ships must stay in bounds,
        // numbers must stay sane, and nothing may panic.
        let mut g = Game::new(0xB51C);
        let dirs = Direction::ALL;
        for frame in 0..(60 * 600) {
            let cmd = Commands {
                movement: Some(dirs[(frame / 45) % 4]),
                shoot: frame % 3 == 0,
                restart: g.phase() == Phase::GameOver,
                pause: false,
            };
            g.update(FIXED_DT, &cmd);
            g.drain_events().for_each(drop);
            for pos in g.enemies.iter().map(|e| e.pos).chain([g.player.pos]) {
                assert!((SHIP_MIN_X..=SHIP_MAX_X).contains(&pos.x), "{pos:?}");
                assert!((SHIP_MIN_Y..=SHIP_MAX_Y).contains(&pos.y), "{pos:?}");
            }
            assert!(g.level >= 1 && g.level <= MAX_LEVEL);
            assert!(g.lives() <= PLAYER_LIVES);
            assert!(g.shots.len() < 64);
        }
    }
}
