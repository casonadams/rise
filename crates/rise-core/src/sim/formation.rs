mod ranks;

use super::{Unit, World, navigation::Course};
use crate::{Command, Duty, EntityId, FactionId, ManagementOrder, Maneuver, Order, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

pub const WAYPOINT_LIMIT: usize = 12;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Formation {
    #[default]
    Block,
    Line,
    Column,
    Wedge,
}

impl Formation {
    pub const fn next(self) -> Self {
        match self {
            Self::Block => Self::Line,
            Self::Line => Self::Column,
            Self::Column => Self::Wedge,
            Self::Wedge => Self::Block,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Block => "Block",
            Self::Line => "Line",
            Self::Column => "Column",
            Self::Wedge => "Wedge",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MarchMode {
    Move,
    AttackMove,
    Patrol,
}

impl MarchMode {
    fn order(self, home: Vec2, destination: Vec2) -> Order {
        match self {
            Self::AttackMove => Order::AttackMove {
                destination,
                target: None,
            },
            Self::Move => Order::MoveTo(destination),
            Self::Patrol => Order::Duty(Duty::Patrolling { home, destination }),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Queueing {
    #[default]
    Replace,
    Append,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct March {
    pub target: Vec2,
    pub face: Option<Vec2>,
    pub formation: Formation,
    pub mode: MarchMode,
    pub queueing: Queueing,
}

impl March {
    pub const fn new(target: Vec2, mode: MarchMode) -> Self {
        Self {
            target,
            face: None,
            formation: Formation::Block,
            mode,
            queueing: Queueing::Replace,
        }
    }

    pub(super) fn direct(cmd: &Command, target: Vec2) -> Self {
        let mode = if matches!(cmd, Command::AttackMove { .. }) {
            MarchMode::AttackMove
        } else {
            MarchMode::Move
        };
        Self::new(target, mode)
    }

    pub fn command(self, units: Vec<EntityId>) -> Command {
        if self != Self::new(self.target, self.mode) {
            return Command::Manage(ManagementOrder::March { units, plan: self });
        }
        let target = self.target;
        match self.mode {
            MarchMode::Move => Command::Move { units, target },
            MarchMode::AttackMove => Command::AttackMove { units, target },
            MarchMode::Patrol => Command::assign(units, Maneuver::Patrol(target)),
        }
    }

    fn eligible(self, unit: &Unit) -> bool {
        self.mode == MarchMode::Move || unit.kind.is_combatant()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Station {
    pub unit: EntityId,
    pub destination: Vec2,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Leg {
    course: Option<Course>,
    destination: Vec2,
    mode: MarchMode,
    pace: Option<i32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct MarchQueue {
    pace: Option<i32>,
    stops: VecDeque<Leg>,
}

pub(super) fn marching(unit: &Unit) -> bool {
    matches!(unit.order, Order::MoveTo(_) | Order::AttackMove { .. })
}

impl World {
    pub fn queued_stops(&self, id: EntityId) -> impl ExactSizeIterator<Item = Vec2> + '_ {
        let stops = self.marches.get(&id).map(|plan| &plan.stops);
        stops
            .map(VecDeque::iter)
            .unwrap_or_default()
            .map(|leg| leg.destination)
    }

    pub(super) fn future_path(&self, id: EntityId) -> impl Iterator<Item = Vec2> + '_ {
        self.marches
            .get(&id)
            .into_iter()
            .flat_map(|q| q.stops.iter())
            .flat_map(|leg| {
                let direct = leg.course.is_none().then_some(leg.destination);
                leg.course.iter().flat_map(Course::points).chain(direct)
            })
    }

    pub(super) fn march_pace(&self, unit: &Unit) -> Option<i32> {
        if matches!(
            unit.order,
            Order::AttackMove {
                target: Some(_),
                ..
            }
        ) {
            return None;
        }
        self.marches.get(&unit.id)?.pace
    }

    fn departure(&self, unit: &Unit, queueing: Queueing) -> Vec2 {
        if queueing == Queueing::Append {
            if let Some(leg) = self.marches.get(&unit.id).and_then(|q| q.stops.back()) {
                return leg.destination;
            }
            if let Order::MoveTo(pos)
            | Order::AttackMove {
                destination: pos, ..
            } = unit.order
            {
                return pos;
            }
        }
        unit.pos
    }

    pub fn march_plan(&self, actor: FactionId, units: &[EntityId], plan: March) -> Vec<Station> {
        let mut squad: Vec<_> = units
            .iter()
            .filter_map(|id| self.units.get(id))
            .filter(|u| u.owner == actor && u.hp > 0 && plan.eligible(u))
            .filter(|u| {
                plan.queueing == Queueing::Replace || self.queued_stops(u.id).len() < WAYPOINT_LIMIT
            })
            .map(|u| ranks::Member {
                id: u.id,
                kind: u.kind,
                pos: self.departure(u, plan.queueing),
            })
            .collect();
        squad.sort_unstable_by_key(|m| m.id);
        squad.dedup_by_key(|m| m.id);
        if squad.is_empty() {
            return Vec::new();
        }
        ranks::arrange(self, &mut squad, plan)
    }

    pub(super) fn march(&mut self, actor: FactionId, units: &[EntityId], plan: March) {
        let stations = self.march_plan(actor, units, plan);
        let pace = if plan.formation == Formation::Block
            || plan.mode == MarchMode::Patrol
            || stations.len() < 2
        {
            None
        } else {
            stations
                .iter()
                .map(|s| self.unit_spec(&self.units[&s.unit]).speed_per_tick)
                .min()
        };
        for station in stations {
            let id = station.unit;
            let unit = &self.units[&id];
            let leg = Leg {
                course: self.course_for(
                    unit.kind,
                    self.departure(unit, plan.queueing),
                    station.destination,
                ),
                destination: station.destination,
                mode: plan.mode,
                pace,
            };
            if plan.queueing == Queueing::Append && marching(&self.units[&id]) {
                self.marches.entry(id).or_default().stops.push_back(leg);
            } else {
                self.start_leg(id, leg, MarchQueue::default());
            }
        }
    }

    fn start_leg(&mut self, id: EntityId, leg: Leg, mut route: MarchQueue) {
        let order = leg.mode.order(self.units[&id].pos, leg.destination);
        self.set_course(id, order, leg.course);
        if leg.mode != MarchMode::Patrol && (leg.pace.is_some() || !route.stops.is_empty()) {
            route.pace = leg.pace;
            self.marches.insert(id, route);
        }
    }

    pub(super) fn finish_leg(&mut self, id: EntityId) {
        if let Some(mut route) = self.marches.remove(&id)
            && let Some(leg) = route.stops.pop_front()
        {
            self.start_leg(id, leg, route);
        } else if let Some(u) = self.units.get_mut(&id) {
            u.order = Order::Idle;
        }
    }
}

#[cfg(test)]
mod tests;
