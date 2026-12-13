use super::{Building, Event, TickReport, TrainOrder, World};
use crate::{
    BuildingKind, EntityId, FactionId, Order, ProductionOrder, ResourceKind, TICKS_PER_SECOND,
    UnitKind, Vec2,
};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RallyJob {
    Work(EntityId, BuildingKind),
    Gather(EntityId, ResourceKind),
}

impl Building {
    pub const fn repeating(&self) -> Option<UnitKind> {
        self.repeat
    }

    pub(super) fn reset_production(&mut self) {
        self.queue.clear();
        self.rally_point = None;
        self.repeat = None;
    }

    fn tick_queue(&mut self) -> Option<UnitKind> {
        let front = self.queue.front_mut()?;
        front.ticks_left = front.ticks_left.saturating_sub(1);
        if front.ticks_left != 0 {
            return None;
        }
        self.queue.pop_front().map(|order| order.kind)
    }
}

impl World {
    pub fn producer(&self, owner: FactionId, id: EntityId) -> Option<&Building> {
        self.buildings.get(&id).filter(|b| {
            b.owner == owner && b.hp > 0 && b.kind.trains_units() && self.city_usable(id)
        })
    }

    pub(super) fn production_order(
        &mut self,
        owner: FactionId,
        id: EntityId,
        order: ProductionOrder,
    ) {
        if self.producer(owner, id).is_none() {
            return;
        }
        let Some(building) = self.buildings.get_mut(&id) else {
            return;
        };
        match order {
            ProductionOrder::ClearRally => building.rally_point = None,
            ProductionOrder::FinishQueue => building.repeat = None,
            ProductionOrder::Repeat(kind) => {
                if building.queue.iter().any(|item| item.kind == kind) {
                    building.repeat = Some(kind);
                }
            }
        }
    }

    pub(super) fn set_rally(&mut self, owner: FactionId, id: EntityId, target: Vec2) {
        let Some(building) = self.producer(owner, id) else {
            return;
        };
        let destination = self.rally_destination(building.kind, target);
        if let Some(b) = self.buildings.get_mut(&id) {
            b.rally_point = Some(destination);
        }
    }

    pub fn rally_job(&self, city: EntityId) -> Option<RallyJob> {
        self.rally_job_at(city, self.buildings.get(&city)?.rally_point?)
    }

    pub fn rally_job_at(&self, city: EntityId, pos: Vec2) -> Option<RallyJob> {
        let city = self
            .buildings
            .get(&city)
            .filter(|b| b.kind == BuildingKind::City)?;
        let tile = pos.to_tile();
        let site = self.buildings.values().find(|b| {
            b.owner == city.owner
                && b.tile == tile
                && b.hp > 0
                && self
                    .worker_slots(b.id)
                    .is_some_and(|slots| slots.available() > 0)
        });
        if let Some(workplace) = site {
            return Some(RallyJob::Work(workplace.id, workplace.kind));
        }
        self.known_deposits(city.owner)
            .find(|d| d.pos.to_tile() == tile)
            .map(|d| RallyJob::Gather(d.id, d.kind))
    }

    pub(super) fn try_train(&mut self, actor: FactionId, building_id: EntityId, kind: UnitKind) {
        let Ok(offer) = self.training_offer(actor, building_id, kind) else {
            return;
        };
        if let Some(faction) = self.factions.get_mut(&actor)
            && let Some(producer) = self.buildings.get_mut(&building_id)
            && faction.resources.spend(offer.cost)
        {
            producer.queue.push_back(TrainOrder {
                kind,
                ticks_left: offer.ticks as u16,
                price: offer.cost,
            });
        }
    }

    pub(super) fn step_training(&mut self, report: &mut TickReport) {
        let recruits: Vec<_> = self
            .buildings
            .values_mut()
            .filter_map(|b| b.tick_queue().map(|kind| (b.id, kind)))
            .collect();
        for (id, kind) in recruits {
            self.deploy(id, kind, report);
        }
        if self.tick.0.is_multiple_of(u64::from(TICKS_PER_SECOND)) {
            self.continue_training();
        }
    }

    fn continue_training(&mut self) {
        let orders: Vec<_> = self
            .buildings
            .values()
            .filter(|b| b.queue.is_empty())
            .filter_map(|b| Some((b.owner, b.id, b.repeat?)))
            .collect();
        for (owner, id, kind) in orders {
            if self.can_act(owner) {
                self.try_train(owner, id, kind);
            }
        }
    }

    fn deploy(&mut self, building: EntityId, kind: UnitKind, report: &mut TickReport) {
        let b = &self.buildings[&building];
        let gate = if kind.is_vessel() {
            b.center()
        } else {
            Vec2::from_tile(b.tile.0 + 2, b.tile.1)
        };
        let (owner, rally) = (b.owner, b.rally_point);
        let pos = self.deployment_position(kind, gate);
        let id = self.spawn_unit(owner, kind, pos);
        report.events.push((owner, Event::Trained(id)));
        let Some(target) = rally else { return };
        match self.rally_job(building) {
            Some(RallyJob::Work(site, _)) => self.order_work(owner, &[id], site),
            Some(RallyJob::Gather(node, _)) => self.order_gather(owner, &[id], node),
            None => {
                let target = self.deployment_position(kind, target);
                self.issue_order(id, Order::MoveTo(target), Some(target));
            }
        }
    }
}
