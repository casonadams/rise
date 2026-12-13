use crate::{
    BuildingKind, Command, EntityId, FIXED_SCALE, FactionId, ShelterOrder, World,
    sim::CITY_ECONOMIC_RADIUS,
};

pub(super) struct Plan {
    pub(super) orders: Vec<Command>,
    pub(super) threats: super::hazards::Hazards,
}

impl Plan {
    pub(super) fn for_raids(world: &World, owner: FactionId) -> Self {
        let mut plan = Self {
            orders: Vec::new(),
            threats: super::hazards::Hazards::workers(world, owner),
        };
        let raids = world
            .intruders(owner)
            .filter(|u| !world.embarked(u))
            .map(|u| u.pos)
            .collect::<Vec<_>>();
        for city in world
            .buildings
            .values()
            .filter(|b| b.owner == owner && b.kind == BuildingKind::City)
        {
            let Some(status) = world.city_garrison(city.id) else {
                continue;
            };
            let nearby = |range| raids.iter().any(|p| p.within(city.center(), range));
            let order = if nearby(CITY_ECONOMIC_RADIUS) {
                let workers = world.town_bell_workers(city.id);
                if workers.is_empty() {
                    continue;
                }
                ShelterOrder::Enter(workers)
            } else if status.sheltering() > 0 && !nearby(CITY_ECONOMIC_RADIUS + 2 * FIXED_SCALE) {
                ShelterOrder::Release
            } else {
                continue;
            };
            plan.orders.push(Command::Shelter {
                city: city.id,
                order,
            });
        }
        plan
    }

    pub(super) fn evacuating(&self, id: EntityId) -> bool {
        self.orders.iter().any(|cmd|
            matches!(cmd, Command::Shelter {order:ShelterOrder::Enter(ids), ..} if ids.contains(&id)))
    }
}
