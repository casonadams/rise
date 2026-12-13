use super::{
    BuildingKind, BuildingWork, ConstructionSite, Deserialize, EntityId, FactionId, Order,
    Serialize, Unit, UnitKind, Vec2, World,
};
use crate::{FIXED_SCALE, types::WorkerAssignment};

const STATIONS: [Vec2; 3] = [
    Vec2::new(FIXED_SCALE * 3 / 4, FIXED_SCALE * 3 / 4),
    Vec2::new(-FIXED_SCALE / 8, FIXED_SCALE),
    Vec2::new(FIXED_SCALE, -FIXED_SCALE / 8),
];
pub const CREW_LIMIT: usize = STATIONS.len();

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Builder {
    id: EntityId,
    resume: Option<WorkerAssignment>,
}

impl Builder {
    fn assigned(self, world: &World, owner: FactionId) -> Option<&Unit> {
        world
            .units
            .get(&self.id)
            .filter(|u| u.order == Order::Construct && u.owner == owner && u.hp > 0)
    }

    pub(super) fn new(unit: &Unit) -> Self {
        Self {
            id: unit.id,
            resume: unit.order.saved_assignment(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Effort(u32);

impl Effort {
    const SOLO_RATE: u32 = 2;

    pub(super) fn from_ticks(ticks: u32) -> Self {
        Self(ticks * Self::SOLO_RATE)
    }

    fn rate(builders: usize) -> u32 {
        Self::SOLO_RATE + builders.clamp(1, CREW_LIMIT) as u32 - 1
    }

    pub(super) fn ticks(self, builders: usize) -> u32 {
        self.0.div_ceil(Self::rate(builders))
    }

    fn contribute(&mut self, builders: usize) -> bool {
        if builders > 0 {
            self.0 = self.0.saturating_sub(Self::rate(builders));
        }
        self.0 == 0
    }
}

impl BuildingWork {
    pub fn center(&self) -> Vec2 {
        Vec2::from_tile(self.tile.0, self.tile.1)
    }
}

impl BuildingKind {
    pub fn crew_ticks(self, builders: usize) -> Option<u32> {
        let effort = Effort::from_ticks(self.construction_ticks()?);
        (builders > 0).then(|| effort.ticks(builders))
    }
}

impl ConstructionSite {
    pub(super) fn status(&self, world: &World) -> Option<BuildingWork> {
        let mut workers = self
            .crew
            .iter()
            .filter_map(|member| member.assigned(world, self.owner))
            .peekable();
        let builder = workers.peek()?.id;
        let mut on_site = 0;
        let mut assigned = 0;
        for worker in workers {
            assigned += 1;
            on_site += usize::from(self.in_reach(world, worker));
        }
        Some(BuildingWork {
            builder,
            kind: self.kind,
            tile: self.tile,
            ticks_left: self
                .effort
                .ticks(if on_site == 0 { assigned } else { on_site }),
            solo_ticks: self.effort.ticks(1),
            on_site,
            assigned,
        })
    }

    pub(super) fn retain_builders(&mut self, world: &World) {
        self.crew
            .retain(|member| member.assigned(world, self.owner).is_some());
    }

    fn station(&self, world: &World, offset: Vec2) -> Vec2 {
        let center = self.center();
        let site = Vec2::new(center.x + offset.x, center.y + offset.y);
        if world.map.overland_connection(center, site) {
            site
        } else {
            center.step_toward(site, FIXED_SCALE * 2 / 5)
        }
    }

    pub(super) fn advance(&mut self, world: &mut World) -> bool {
        let mut ready = 0;
        let center = self.center();
        for (member, offset) in self.crew.iter().zip(STATIONS) {
            let Some(worker) = world.units.get(&member.id) else {
                continue;
            };
            let goal = if self.in_reach(world, worker) {
                ready += 1;
                let station = self.station(world, offset);
                if world.map.overland_connection(worker.pos, station) {
                    station
                } else {
                    center
                }
            } else {
                center
            };
            if worker.pos != goal {
                world.advance_toward(&worker.clone(), goal);
            }
        }
        self.effort.contribute(ready)
    }

    pub(super) fn release(&self, world: &mut World) {
        for member in &self.crew {
            world.resume_assignment(member.id, self.owner, member.resume);
        }
    }
}

impl World {
    pub(in crate::sim) fn worker_project(&self, id: EntityId) -> Option<&ConstructionSite> {
        self.construction
            .iter()
            .find(|site| site.crew.iter().any(|member| member.id == id))
    }

    pub fn construction_target(&self, worker: &Unit) -> Option<Vec2> {
        if worker.order != Order::Construct {
            return None;
        }
        Some(self.worker_project(worker.id)?.center())
    }

    pub fn builder_candidate(&self, owner: FactionId, id: EntityId) -> Option<&Unit> {
        self.units.get(&id).filter(|u| {
            u.owner == owner
                && u.kind == UnitKind::Citizen
                && u.hp > 0
                && self.worker_project(id).is_none()
        })
    }

    pub fn builders_for(
        &self,
        owner: FactionId,
        selected: &[EntityId],
        tile: (i32, i32),
    ) -> Vec<EntityId> {
        let taken = self
            .projects(owner)
            .find(|site| site.tile == tile)
            .map_or(0, |site| site.crew.len());
        let center = Vec2::from_tile(tile.0, tile.1);
        let mut choices = selected
            .iter()
            .filter_map(|&id| self.builder_candidate(owner, id))
            .map(|u| (u.pos.distance_sq(center), u.id))
            .collect::<Vec<_>>();
        choices.sort_unstable();
        choices.dedup();
        choices
            .into_iter()
            .take(CREW_LIMIT.saturating_sub(taken))
            .map(|(_, id)| id)
            .collect()
    }

    pub(in crate::sim) fn assist_construction(
        &mut self,
        owner: FactionId,
        id: EntityId,
        tile: (i32, i32),
    ) {
        let Some(builder) = self.builder_candidate(owner, id).map(Builder::new) else {
            return;
        };
        let Some(site) = self
            .construction
            .iter_mut()
            .find(|site| site.owner == owner && site.tile == tile && site.crew.len() < CREW_LIMIT)
        else {
            return;
        };
        site.crew.push(builder);
        let goal = site.center();
        self.issue_order(id, Order::Construct, Some(goal));
    }
}
