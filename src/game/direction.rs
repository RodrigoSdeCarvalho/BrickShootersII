use macroquad::math::{vec2, Vec2};

/// The four directions ships move, face and shoot in. Nothing moves
/// diagonally in this game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

impl Direction {
    pub const ALL: [Direction; 4] = [Direction::Left, Direction::Right, Direction::Up, Direction::Down];

    /// Unit vector in screen coordinates (y grows downwards).
    pub fn unit(self) -> Vec2 {
        match self {
            Direction::Up => vec2(0.0, -1.0),
            Direction::Down => vec2(0.0, 1.0),
            Direction::Left => vec2(-1.0, 0.0),
            Direction::Right => vec2(1.0, 0.0),
        }
    }

    /// Clockwise rotation, in radians, that turns a sprite drawn facing up
    /// so it faces this direction.
    pub fn rotation(self) -> f32 {
        use std::f32::consts::{FRAC_PI_2, PI};
        match self {
            Direction::Up => 0.0,
            Direction::Right => FRAC_PI_2,
            Direction::Down => PI,
            Direction::Left => 3.0 * FRAC_PI_2,
        }
    }

    pub fn is_vertical(self) -> bool {
        matches!(self, Direction::Up | Direction::Down)
    }

    /// Direction along the dominant axis of `v`; `None` for the zero vector.
    /// Ties go to the vertical axis.
    pub fn dominant(v: Vec2) -> Option<Direction> {
        if v.x == 0.0 && v.y == 0.0 {
            return None;
        }
        Some(if v.x.abs() > v.y.abs() {
            if v.x > 0.0 {
                Direction::Right
            } else {
                Direction::Left
            }
        } else if v.y > 0.0 {
            Direction::Down
        } else {
            Direction::Up
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dominant_axis() {
        assert_eq!(Direction::dominant(vec2(3.0, 1.0)), Some(Direction::Right));
        assert_eq!(Direction::dominant(vec2(-3.0, 1.0)), Some(Direction::Left));
        assert_eq!(Direction::dominant(vec2(1.0, -3.0)), Some(Direction::Up));
        assert_eq!(Direction::dominant(vec2(2.0, 2.0)), Some(Direction::Down));
        assert_eq!(Direction::dominant(Vec2::ZERO), None);
    }

    #[test]
    fn units_are_unit() {
        for d in Direction::ALL {
            assert!((d.unit().length() - 1.0).abs() < f32::EPSILON);
        }
    }
}
