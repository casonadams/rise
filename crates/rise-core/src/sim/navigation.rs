mod path;
#[cfg(test)]
mod tests;

use super::{Landscape, Unit, World};
use crate::{BuildingKind, EntityId, Map, Order, Terrain, UnitKind, Vec2};
use path::Grid;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

type Tile = (i32, i32);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Crossing {
    Open,
    Overland,
    Sailing,
}

impl Crossing {
    const fn allows(self, ground: Terrain) -> bool {
        match self {
            Self::Open => true,
            Self::Overland => !matches!(ground, Terrain::Water),
            Self::Sailing => !ground.is_land(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Course {
    last: Vec2,
    goal: Vec2,
    turns: Vec<Vec2>,
}

impl Course {
    fn plan(grid: Grid<'_>, from: Vec2, goal: Vec2) -> Option<Self> {
        Some(Self {
            last: from,
            goal,
            turns: grid.waypoints(from, goal)?,
        })
    }

    pub(super) fn points(&self) -> impl Iterator<Item = Vec2> + '_ {
        self.turns.iter().rev().copied().chain([self.goal])
    }

    fn step(&mut self, grid: Grid<'_>, speed: i32) -> Option<Vec2> {
        let aim = self.turns.last().copied().unwrap_or(self.goal);
        let mut next = self.last.step_toward(aim, speed);
        if !grid.clear(self.last, next) {
            // A rounded step may clip a corner even when the original sight line was clear.
            self.turns = grid.centered_path(self.last, self.goal)?;
            next = self.last.step_toward(*self.turns.last()?, speed);
        }
        self.last = next;
        if self.turns.last() == Some(&next) {
            self.turns.pop();
        }
        Some(next)
    }
}

impl Map {
    pub fn overland_connection(&self, from: Vec2, to: Vec2) -> bool {
        let terrain = Grid {
            map: self,
            crossing: Crossing::Overland,
        };
        terrain.allows(from.to_tile()) && terrain.clear(from, to)
    }
}

impl World {
    fn crossing(&self, kind: UnitKind) -> Crossing {
        if kind.is_vessel() {
            return Crossing::Sailing;
        }
        self.land_crossing()
    }

    fn land_crossing(&self) -> Crossing {
        match self.settings.landscape {
            Landscape::Riverlands => Crossing::Overland,
            Landscape::Heartland
            | Landscape::Highlands
            | Landscape::Woodlands
            | Landscape::Archipelago => Crossing::Open,
        }
    }

    pub(super) fn overland_path(&self, start: Vec2, end: Vec2) -> Option<Vec<Vec2>> {
        if !self.map.same_landmass(start.to_tile(), end.to_tile()) {
            return None;
        }
        let terrain = Grid {
            map: &self.map,
            crossing: Crossing::Overland,
        };
        let mut path = terrain.waypoints(start, end)?;
        path.push(start);
        path.reverse();
        path.push(end);
        Some(path)
    }

    pub fn embarked(&self, unit: &Unit) -> bool {
        let (x, y) = unit.pos.to_tile();
        !unit.kind.is_vessel()
            && self.settings.landscape == Landscape::Archipelago
            && self.map.terrain_at(x, y) == Terrain::Water
    }

    pub fn waypoints(&self, id: EntityId) -> impl Iterator<Item = Vec2> + '_ {
        let active = self.courses.get(&id);
        let direct = self.units.get(&id).and_then(|unit| {
            if active.is_none()
                && let Order::MoveTo(p) | Order::AttackMove { destination: p, .. } = unit.order
            {
                Some(p)
            } else {
                None
            }
        });
        active
            .into_iter()
            .flat_map(Course::points)
            .chain(direct)
            .chain(self.future_path(id))
    }

    pub(super) fn rally_destination(&self, kind: BuildingKind, goal: Vec2) -> Vec2 {
        let crossing = if kind == BuildingKind::Harbor {
            Crossing::Sailing
        } else {
            self.land_crossing()
        };
        legal_stop(&self.map, crossing, self.clamp_pos(goal))
    }

    pub(super) fn movement_bounds(&self) -> (Vec2, Vec2) {
        let margin = i32::from(!self.settings.landscape.has_waterways());
        (
            Vec2::from_tile(margin, margin),
            Vec2::from_tile(self.map.width - 1 - margin, self.map.height - 1 - margin),
        )
    }

    pub(super) fn clamp_pos(&self, pos: Vec2) -> Vec2 {
        let (min, max) = self.movement_bounds();
        Vec2::new(pos.x.clamp(min.x, max.x), pos.y.clamp(min.y, max.y))
    }

    pub(super) fn move_destination(&self, kind: UnitKind, goal: Vec2) -> Vec2 {
        legal_stop(&self.map, self.crossing(kind), goal)
    }

    pub(super) fn issue_order(&mut self, id: EntityId, order: Order, goal: Option<Vec2>) {
        let Some(unit) = self.units.get(&id) else {
            return;
        };
        if unit.order == order && goal.is_none() {
            return;
        }
        let route = goal.and_then(|target| self.course_for(unit.kind, unit.pos, target));
        self.set_course(id, order, route);
    }

    pub(super) fn course_for(&self, kind: UnitKind, from: Vec2, goal: Vec2) -> Option<Course> {
        let crossing = self.crossing(kind);
        if crossing == Crossing::Open || from == goal {
            return None;
        }
        Course::plan(
            Grid {
                map: &self.map,
                crossing,
            },
            from,
            goal,
        )
    }

    pub(super) fn set_course(&mut self, id: EntityId, order: Order, route: Option<Course>) {
        let Some(unit) = self.units.get_mut(&id) else {
            return;
        };
        self.marches.remove(&id);
        unit.order = order;
        if let Some(route) = route {
            self.courses.insert(id, route);
        } else {
            self.courses.remove(&id);
        }
    }

    pub(super) fn advance_toward(&mut self, unit: &Unit, target: Vec2) -> bool {
        let speed = self.effective_speed(unit);
        let crossing = self.crossing(unit.kind);
        let goal = self.move_destination(unit.kind, target);
        let next = if crossing == Crossing::Open {
            unit.pos.step_toward(goal, speed)
        } else {
            let grid = Grid {
                map: &self.map,
                crossing,
            };
            let Some(next) = follow(&mut self.courses, grid, unit, goal, speed) else {
                return true;
            };
            next
        };
        if let Some(actor) = self.units.get_mut(&unit.id) {
            actor.pos = next;
        }
        if next == goal {
            self.courses.remove(&unit.id);
            return true;
        }
        false
    }
}

fn follow(
    courses: &mut BTreeMap<EntityId, Course>,
    grid: Grid<'_>,
    unit: &Unit,
    goal: Vec2,
    speed: i32,
) -> Option<Vec2> {
    if courses
        .get(&unit.id)
        .is_none_or(|c| c.last != unit.pos || c.goal != goal)
    {
        courses.insert(unit.id, Course::plan(grid, unit.pos, goal)?);
    }
    courses.get_mut(&unit.id)?.step(grid, speed)
}

fn legal_stop(map: &Map, crossing: Crossing, goal: Vec2) -> Vec2 {
    if crossing == Crossing::Open {
        return goal;
    }
    let grid = Grid { map, crossing };
    let origin = goal.to_tile();
    if grid.allows(origin) {
        return goal;
    }
    for radius in 1..=map.width.max(map.height) {
        let nearest = super::movement::ring(origin, radius)
            .filter(|&tile| grid.allows(tile))
            .map(|(x, y)| Vec2::from_tile(x, y))
            .min_by_key(|p| p.distance_sq(goal));
        if let Some(pos) = nearest {
            return pos;
        }
    }
    goal
}
