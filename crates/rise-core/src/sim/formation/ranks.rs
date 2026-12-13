use super::{Formation, March, Station, World};
use crate::{EntityId, FIXED_SCALE, UnitKind, Vec2, fixed::isqrt_u64};
use std::collections::BTreeSet;

pub(super) struct Member {
    pub(super) id: EntityId,
    pub(super) kind: UnitKind,
    pub(super) pos: Vec2,
}

impl Member {
    fn priority(&self) -> u8 {
        match self.kind {
            UnitKind::Cavalry | UnitKind::Hoplite | UnitKind::Warship => 0,
            UnitKind::Scout | UnitKind::Slinger => 1,
            UnitKind::Siege => 2,
            UnitKind::SupplyWagon
            | UnitKind::Citizen
            | UnitKind::Merchant
            | UnitKind::Caravan
            | UnitKind::FishingBoat
            | UnitKind::TradeShip => 3,
        }
    }
}

pub(super) fn arrange(world: &World, squad: &mut [Member], plan: March) -> Vec<Station> {
    let center = world.clamp_pos(plan.target);
    if plan.formation == Formation::Block && plan.face.is_none() {
        return block(world, squad, center);
    }
    let facing = Facing::new(world, squad, center, plan.face);
    squad.sort_unstable_by_key(|m| (m.priority(), std::cmp::Reverse(facing.depth(m.pos)), m.id));
    let widths = rows(plan.formation, squad);
    let mut used = BTreeSet::new();
    let mut result = Vec::with_capacity(squad.len());
    for (row, &width) in widths.iter().enumerate() {
        let rank = &mut squad[result.len()..result.len() + width];
        rank.sort_unstable_by_key(|m| (facing.lateral(m.pos), m.id));
        for (column, m) in rank.iter().enumerate() {
            let point = facing.slot(center, offset(column, width), -offset(row, widths.len()));
            let destination = vacancy(world, point, m.kind, &used);
            used.insert(destination.to_tile());
            result.push(Station {
                unit: m.id,
                destination,
            });
        }
    }
    result
}

fn offset(index: usize, count: usize) -> i32 {
    (2 * index as i32 + 1 - count as i32) * (FIXED_SCALE / 2)
}

fn rows(formation: Formation, squad: &[Member]) -> Vec<usize> {
    let mut left = squad.len();
    let width = match formation {
        Formation::Block => 1 + isqrt_u64((left - 1) as u64) as usize,
        Formation::Column => {
            if left <= 6 {
                1
            } else {
                2
            }
        }
        Formation::Line => squad
            .iter()
            .take_while(|m| m.priority() == 0)
            .count()
            .max(left.div_ceil(2))
            .min(12),
        Formation::Wedge => 1,
    };
    let mut rows = Vec::new();
    while left > 0 {
        let size = if formation == Formation::Wedge {
            1 + 2 * rows.len()
        } else {
            width
        };
        rows.push(left.min(size));
        left = left.saturating_sub(size);
    }
    rows
}

struct Facing(Vec2);

impl Facing {
    fn new(world: &World, squad: &[Member], center: Vec2, aim: Option<Vec2>) -> Self {
        let (from, to) = if let Some(aim) = aim {
            (center, world.clamp_pos(aim))
        } else {
            let (x, y) = squad.iter().fold((0_i64, 0_i64), |(x, y), m| {
                (x + i64::from(m.pos.x), y + i64::from(m.pos.y))
            });
            let n = squad.len() as i64;
            (Vec2::new((x / n) as i32, (y / n) as i32), center)
        };
        let gap = from.distance(to);
        if gap == 0 {
            return Self(Vec2::new(0, -FIXED_SCALE));
        }
        Self(Vec2::new(
            (to.x - from.x) * FIXED_SCALE / gap,
            (to.y - from.y) * FIXED_SCALE / gap,
        ))
    }

    fn depth(&self, pos: Vec2) -> i64 {
        i64::from(self.0.x) * i64::from(pos.x) + i64::from(self.0.y) * i64::from(pos.y)
    }

    fn lateral(&self, pos: Vec2) -> i64 {
        i64::from(self.0.y) * i64::from(pos.x) - i64::from(self.0.x) * i64::from(pos.y)
    }

    fn slot(&self, center: Vec2, side: i32, depth: i32) -> Vec2 {
        Vec2::new(
            center.x + (self.0.x * depth + self.0.y * side) / FIXED_SCALE,
            center.y + (self.0.y * depth - self.0.x * side) / FIXED_SCALE,
        )
    }
}

fn vacancy(world: &World, point: Vec2, kind: UnitKind, used: &BTreeSet<(i32, i32)>) -> Vec2 {
    let goal = world.clamp_pos(point);
    let start = goal.to_tile();
    let available = |tile| !used.contains(&tile) && world.can_stand(kind, tile);
    if available(start) {
        return goal;
    }
    let (lo, hi) = world.movement_bounds();
    for radius in 1..=world.map.width.max(world.map.height) {
        let nearest = super::super::movement::ring(start, radius)
            .filter(|&t| available(t))
            .map(|(x, y)| Vec2::from_tile(x, y))
            .filter(|p| p.x >= lo.x && p.x <= hi.x && p.y >= lo.y && p.y <= hi.y)
            .min_by_key(|p| p.distance_sq(goal));
        if let Some(pos) = nearest {
            return pos;
        }
    }
    world.move_destination(kind, goal)
}

fn block(world: &World, squad: &mut [Member], target: Vec2) -> Vec<Station> {
    squad.sort_unstable_by_key(|m| (m.pos.y, m.pos.x, m.id));
    let cols = 1 + isqrt_u64((squad.len() - 1) as u64) as usize;
    let rows = squad.len().div_ceil(cols);
    let (min, max) = world.movement_bounds();
    let (left, dx) = axis(target.x, min.x, max.x, cols);
    let (top, dy) = axis(target.y, min.y, max.y, rows);
    let mut stations = Vec::with_capacity(squad.len());
    for (row, rank) in squad.chunks_mut(cols).enumerate() {
        rank.sort_unstable_by_key(|m| (m.pos.x, m.pos.y, m.id));
        let inset = (cols - rank.len()) as i32 * dx / 2;
        for (col, m) in rank.iter().enumerate() {
            let slot = Vec2::new(left + inset + col as i32 * dx, top + row as i32 * dy);
            stations.push(Station {
                unit: m.id,
                destination: world.move_destination(m.kind, slot),
            });
        }
    }
    stations
}

fn axis(target: i32, min: i32, max: i32, count: usize) -> (i32, i32) {
    let gaps = (count - 1) as i32;
    let spacing = FIXED_SCALE.min((max - min) / gaps.max(1));
    let span = spacing * gaps;
    ((target - span / 2).clamp(min, max - span), spacing)
}
