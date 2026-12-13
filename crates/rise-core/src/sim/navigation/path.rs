use super::{Crossing, Tile};
use crate::{FIXED_SCALE, Map, Vec2};
use std::{cmp::Reverse, collections::BinaryHeap};

#[derive(Clone, Copy)]
pub(super) struct Grid<'a> {
    pub(super) map: &'a Map,
    pub(super) crossing: Crossing,
}

impl Grid<'_> {
    pub(super) fn allows(self, (x, y): Tile) -> bool {
        self.map.in_bounds(x, y) && self.crossing.allows(self.map.terrain_at(x, y))
    }

    fn can_step(self, (x, y): Tile, (u, v): Tile) -> bool {
        self.allows((u, v)) && (u == x || v == y || (self.allows((u, y)) && self.allows((x, v))))
    }

    pub(super) fn waypoints(self, start: Vec2, goal: Vec2) -> Option<Vec<Vec2>> {
        if self.clear(start, goal) {
            return Some(Vec::new());
        }
        let path = self.search(start.to_tile(), goal.to_tile())?;
        let mut points = Vec::new();
        let mut anchor = start;
        let mut last = start;
        for tile in path.into_iter().rev() {
            let next = center(tile);
            if !self.clear(anchor, next) {
                points.push(last);
                anchor = last;
            }
            last = next;
        }
        if !self.clear(anchor, goal) {
            points.push(last);
        }
        points.reverse();
        Some(points)
    }

    pub(super) fn centered_path(self, from: Vec2, goal: Vec2) -> Option<Vec<Vec2>> {
        let mut path = self.search(from.to_tile(), goal.to_tile())?;
        path.push(from.to_tile());
        Some(path.into_iter().map(center).collect())
    }

    fn search(self, start: Tile, goal: Tile) -> Option<Vec<Tile>> {
        let size = self.map.tiles.len();
        let mut best = vec![i32::MAX; size];
        let mut via = vec![start; size];
        let mut open = BinaryHeap::new();
        let h = estimate(start, goal);
        best[self.map.index(start.0, start.1)?] = 0;
        open.push(Reverse((h, h, start)));
        while let Some(Reverse((f, h, tile))) = open.pop() {
            if tile == goal {
                return self.trace(&via, start, goal);
            }
            let actual = f - h;
            if best[self.map.index(tile.0, tile.1)?] < actual {
                continue;
            }
            for next in self.neighbors(tile) {
                let cost = actual + estimate(tile, next);
                let index = self.map.index(next.0, next.1)?;
                if best[index] <= cost {
                    continue;
                }
                best[index] = cost;
                via[index] = tile;
                let remaining = estimate(next, goal);
                open.push(Reverse((cost + remaining, remaining, next)));
            }
        }
        None
    }

    fn trace(self, via: &[Tile], start: Tile, goal: Tile) -> Option<Vec<Tile>> {
        let mut path = vec![goal];
        let mut current = goal;
        while current != start {
            current = via[self.map.index(current.0, current.1)?];
            path.push(current);
        }
        Some(path)
    }

    fn neighbors(self, (x, y): Tile) -> impl Iterator<Item = Tile> {
        (y - 1..=y + 1)
            .flat_map(move |v| (x - 1..=x + 1).map(move |u| (u, v)))
            .filter(move |&next| next != (x, y) && self.can_step((x, y), next))
    }

    pub(super) fn clear(self, from: Vec2, to: Vec2) -> bool {
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let mut here = from.to_tile();
        let goal = to.to_tile();
        while here != goal {
            let x = edge(here.0, from.x, dx) * i64::from(dy.abs());
            let y = edge(here.1, from.y, dy) * i64::from(dx.abs());
            let step_x = here.0 != goal.0 && (here.1 == goal.1 || x <= y);
            let step_y = here.1 != goal.1 && (here.0 == goal.0 || y <= x);
            let next = (
                here.0 + i32::from(step_x) * dx.signum(),
                here.1 + i32::from(step_y) * dy.signum(),
            );
            if !self.can_step(here, next) {
                return false;
            }
            here = next;
        }
        true
    }
}

fn edge(tile: i32, origin: i32, delta: i32) -> i64 {
    let boundary = (tile + i32::from(delta > 0)) * FIXED_SCALE;
    i64::from((boundary - origin).abs())
}

fn center((x, y): Tile) -> Vec2 {
    Vec2::from_tile(x, y)
}

fn estimate((x, y): Tile, (u, v): Tile) -> i32 {
    let (a, b) = ((x - u).abs(), (y - v).abs());
    10 * a.max(b) + 4 * a.min(b)
}
