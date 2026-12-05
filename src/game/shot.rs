use macroquad::math::Vec2;

use super::direction::Direction;
use crate::config::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotOwner {
    Player,
    Enemy,
}

#[derive(Debug, Clone)]
pub struct Shot {
    pub pos: Vec2,
    pub direction: Direction,
    pub owner: ShotOwner,
    /// Set when the shot hit something or left the playfield; removed at the
    /// end of the step.
    pub spent: bool,
}

impl Shot {
    /// A shot fired by a ship at `ship_pos` facing `direction`; it appears
    /// just in front of the ship's nose.
    pub fn fired_by(ship_pos: Vec2, direction: Direction, owner: ShotOwner) -> Self {
        Shot { pos: ship_pos + direction.unit() * SHOT_SPAWN_OFFSET, direction, owner, spent: false }
    }

    pub fn integrate(&mut self, dt: f32) {
        self.pos += self.direction.unit() * SHOT_SPEED * dt;
        if !(SHOT_MIN_X..=SHOT_MAX_X).contains(&self.pos.x) || !(SHOT_MIN_Y..=SHOT_MAX_Y).contains(&self.pos.y) {
            self.spent = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use macroquad::math::vec2;

    #[test]
    fn flies_and_leaves_the_playfield() {
        let mut s = Shot::fired_by(vec2(300.0, 300.0), Direction::Right, ShotOwner::Player);
        assert_eq!(s.pos, vec2(340.0, 300.0));
        s.integrate(0.1);
        assert_eq!(s.pos, vec2(340.0 + SHOT_SPEED * 0.1, 300.0));
        assert!(!s.spent);
        s.integrate(1.0);
        assert!(s.spent);
    }
}
