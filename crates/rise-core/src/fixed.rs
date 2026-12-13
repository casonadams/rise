use serde::{Deserialize, Serialize};

pub const FIXED_SCALE: i32 = 1000;

#[derive(
    Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash,
)]
pub struct Vec2 {
    pub x: i32,
    pub y: i32,
}

impl Vec2 {
    pub const ZERO: Self = Self { x: 0, y: 0 };

    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub const fn from_tile(tx: i32, ty: i32) -> Self {
        Self {
            x: tx * FIXED_SCALE + FIXED_SCALE / 2,
            y: ty * FIXED_SCALE + FIXED_SCALE / 2,
        }
    }

    pub const fn to_tile(self) -> (i32, i32) {
        (
            self.x.div_euclid(FIXED_SCALE),
            self.y.div_euclid(FIXED_SCALE),
        )
    }

    pub const fn distance_sq(self, other: Self) -> i64 {
        let dx = (self.x as i64) - (other.x as i64);
        let dy = (self.y as i64) - (other.y as i64);
        dx * dx + dy * dy
    }

    pub fn within(self, other: Self, radius: i32) -> bool {
        radius >= 0 && self.distance_sq(other) <= i64::from(radius).pow(2)
    }

    pub fn distance(self, other: Self) -> i32 {
        isqrt_u64(self.distance_sq(other) as u64) as i32
    }

    pub fn step_toward(self, target: Self, max_step: i32) -> Self {
        let dx = (target.x as i64) - (self.x as i64);
        let dy = (target.y as i64) - (self.y as i64);
        let dist_sq = (dx * dx + dy * dy) as u64;
        let step_sq = (max_step as i64 * max_step as i64) as u64;
        if dist_sq == 0 || dist_sq <= step_sq {
            return target;
        }
        let dist = isqrt_u64(dist_sq) as i64;
        if dist == 0 {
            return target;
        }
        Self {
            x: self.x + ((dx * max_step as i64) / dist) as i32,
            y: self.y + ((dy * max_step as i64) / dist) as i32,
        }
    }
}

pub const fn isqrt_u64(n: u64) -> u64 {
    if n < 2 {
        return n;
    }
    let mut x = 1u64 << ((64 - n.leading_zeros()).div_ceil(2));
    loop {
        let next = (x + n / x) / 2;
        if next >= x {
            return x;
        }
        x = next;
    }
}
