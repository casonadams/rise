use super::TILE;
use rise_core::Map;
use std::collections::BTreeSet;

type Point = (i32, i32);

#[derive(Default)]
pub(super) struct Shore(BTreeSet<(Point, Point)>);

impl Shore {
    pub(super) fn trace(&mut self, map: &Map, x: i32, y: i32) {
        let a = (x, y);
        let b = (x + 1, y);
        let c = (x + 1, y + 1);
        let d = (x, y + 1);
        for (u, v, edge) in [
            (x, y - 1, (a, b)),
            (x + 1, y, (b, c)),
            (x, y + 1, (c, d)),
            (x - 1, y, (d, a)),
        ] {
            if !map.terrain_at(u, v).is_land() {
                self.0.insert(edge);
            }
        }
    }

    fn follow(&mut self, from: Point, to: Point) -> Option<Point> {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        // Keep land on the right, even where two islands share one corner.
        [(-dy, dx), (dx, dy), (dy, -dx)]
            .into_iter()
            .map(|(u, v)| (to.0 + u, to.1 + v))
            .find(|&next| self.0.remove(&(to, next)))
    }

    pub(super) fn path(mut self) -> String {
        let mut svg = String::new();
        while let Some((start, mut b)) = self.0.pop_first() {
            let mut a = start;
            let mut ring = vec![a];
            while b != start {
                ring.push(b);
                let Some(c) = self.follow(a, b) else { break };
                (a, b) = (b, c);
            }
            outline(&mut svg, &ring);
        }
        svg
    }
}

fn midpoint(a: Point, b: Point) -> Point {
    ((a.0 + b.0) * (TILE / 2), (a.1 + b.1) * (TILE / 2))
}

fn outline(svg: &mut String, ring: &[Point]) {
    let n = ring.len();
    let first = ring[0];
    let (x, y) = if first.0 == 0 || first.1 == 0 {
        (first.0 * TILE, first.1 * TILE)
    } else {
        midpoint(ring[n - 1], first)
    };
    svg.push_str(&format!("M{x} {y}"));
    for (i, &b) in ring.iter().enumerate() {
        let a = ring[(i + n - 1) % n];
        let c = ring[(i + 1) % n];
        if a.0 == c.0 || a.1 == c.1 {
            continue;
        }
        if i > 0 {
            let (u, v) = midpoint(a, b);
            svg.push_str(&format!("L{u} {v}"));
        }
        let (u, v) = midpoint(b, c);
        svg.push_str(&format!("Q{} {} {u} {v}", b.0 * TILE, b.1 * TILE));
    }
    svg.push('Z');
}
