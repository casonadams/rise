use super::{GATHER_RANGE, Unit, World};
use crate::{
    Duty, Order, ResourceKind, UnitKind, Vec2,
    types::{EntityId, FactionId, WorkerAssignment},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Labor {
    Harvest(ResourceKind),
    Build,
    Repair,
}

impl Order {
    pub(super) fn saved_assignment(self) -> Option<WorkerAssignment> {
        match self {
            Order::Work(id) => Some(WorkerAssignment::Work(id)),
            Order::Gather(id) => Some(WorkerAssignment::Gather(id)),
            Order::Garrison { resume, .. } => resume,
            Order::Idle
            | Order::MoveTo(_)
            | Order::Attack(_)
            | Order::AttackMove { .. }
            | Order::Duty(_)
            | Order::Construct
            | Order::Trade(_)
            | Order::Fish(_)
            | Order::DeployMerchant { .. } => None,
        }
    }
}

impl World {
    pub(super) fn resume_assignment(
        &mut self,
        id: EntityId,
        owner: FactionId,
        assignment: Option<WorkerAssignment>,
    ) {
        self.set_course(id, Order::Idle, None);
        match assignment {
            Some(WorkerAssignment::Work(building)) => self.order_work(owner, &[id], building),
            Some(WorkerAssignment::Gather(node))
                if self.nodes.get(&node).is_some_and(|n| n.remaining > 0) =>
            {
                self.order_gather(owner, &[id], node)
            }
            Some(WorkerAssignment::Gather(_)) | None => {}
        }
    }

    pub(super) fn in_gathering_range(&self, unit: &Unit, pos: Vec2) -> bool {
        unit.pos.within(pos, GATHER_RANGE) && !self.embarked(unit)
    }

    pub fn labor_at_site(&self, worker: &Unit) -> Option<(Labor, Vec2)> {
        if worker.kind != UnitKind::Citizen {
            return None;
        }
        match worker.order {
            Order::Work(id) => {
                let site = self.buildings.get(&id)?;
                let job = Labor::Harvest(site.kind.worker_resource()?);
                (site.owner == worker.owner
                    && site.hp > 0
                    && self.worker_in_reach(worker, site.center()))
                .then_some((job, site.center()))
            }
            Order::Gather(id) => {
                let node = self.nodes.get(&id)?;
                (node.remaining > 0
                    && self.in_gathering_range(worker, node.pos)
                    && self.sees_target(worker, node.pos))
                .then_some((Labor::Harvest(node.kind), node.pos))
            }
            Order::Construct => {
                let site = self.worker_project(worker.id)?;
                site.in_reach(self, worker)
                    .then_some((Labor::Build, site.center()))
            }
            Order::Duty(Duty::Repairing(id)) => {
                let pos = self.buildings.get(&id)?.center();
                (self.can_repair(worker.owner, id) && self.in_repair_range(worker, pos))
                    .then_some((Labor::Repair, pos))
            }
            Order::Duty(
                Duty::Holding
                | Duty::Patrolling { .. }
                | Duty::Escorting(_)
                | Duty::Exploring(_)
                | Duty::Recovering(_),
            )
            | Order::Idle
            | Order::MoveTo(_)
            | Order::Attack(_)
            | Order::Garrison { .. }
            | Order::Trade(_)
            | Order::Fish(_)
            | Order::DeployMerchant { .. }
            | Order::AttackMove { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BuildingKind, FIXED_SCALE};

    #[test]
    fn assignment_only_counts_as_labor_within_reach_of_a_working_site() {
        let mut world = World::new_skirmish(17, &["Home", "West"]);
        let farm = world
            .buildings
            .values()
            .find(|b| b.owner == FactionId(0) && b.kind == BuildingKind::Farm)
            .unwrap();
        let (id, pos) = (farm.id, farm.center());
        let mut worker = world
            .units
            .values()
            .find(|u| u.order == Order::Work(id))
            .unwrap()
            .clone();
        for (distance, active) in [(0, true), (FIXED_SCALE, true), (FIXED_SCALE + 1, false)] {
            worker.pos = Vec2::new(pos.x + distance, pos.y);
            let expected = active.then_some((Labor::Harvest(ResourceKind::Food), pos));
            assert_eq!(world.labor_at_site(&worker), expected);
        }
        worker.pos = pos;
        world.buildings.get_mut(&id).unwrap().hp = 0;
        assert_eq!(world.labor_at_site(&worker), None);
    }
}
