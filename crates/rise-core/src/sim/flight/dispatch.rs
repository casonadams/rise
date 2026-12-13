use super::{
    AIRLIFT_CAPACITY, AirService, BOARDING_RADIUS, Flight, FlightBlock, FlightOffer, FlightPlan,
    FlightRoute,
};
use crate::{
    Building, BuildingKind, Duty, EntityId, FIXED_SCALE, FactionId, Order, TICKS_PER_SECOND,
    UnitKind, Vec2, Visibility, World,
};

impl World {
    pub fn flight_offer(
        &self,
        owner: FactionId,
        field: EntityId,
        service: AirService,
    ) -> Result<FlightOffer, FlightBlock> {
        let f = self.factions.get(&owner).ok_or(FlightBlock::Unavailable)?;
        let base = self
            .buildings
            .get(&field)
            .filter(|b| b.owner == owner && b.kind == BuildingKind::Airfield && b.hp > 0)
            .ok_or(FlightBlock::Unavailable)?;
        if !self.can_act(owner) || !base.kind.unlocked(f.age, f.tech) {
            return Err(FlightBlock::Unavailable);
        }
        if !base.district_center().is_some_and(|city| {
            self.buildings
                .get(&city)
                .is_some_and(|b| b.owner == owner && b.hp > 0 && self.city_usable(city))
        }) {
            return Err(FlightBlock::Disconnected);
        }
        if self.flights.contains_key(&field) {
            return Err(FlightBlock::Busy);
        }
        let origin = base.center();
        let reserves = if service == AirService::Airlift {
            let count = self.boarding_party(owner, origin).len();
            if count == 0 {
                return Err(FlightBlock::NoReserves);
            }
            count
        } else {
            0
        };
        Ok(FlightOffer {
            origin,
            range: AirService::range(f.age),
            price: service.price(),
            reserves,
        })
    }

    fn boarding_party(&self, owner: FactionId, origin: Vec2) -> Vec<EntityId> {
        let mut reserves: Vec<_> = self
            .units
            .values()
            .filter(|unit| unit.owner == owner && unit.hp > 0 && !self.embarked(unit))
            .filter(|unit| unit.kind.is_land_combatant() || unit.kind == UnitKind::SupplyWagon)
            .filter(|unit| {
                matches!(unit.order, Order::Idle | Order::Duty(Duty::Holding))
                    && unit.pos.within(origin, BOARDING_RADIUS)
            })
            .map(|u| (u.pos.distance_sq(origin), u.id))
            .collect();
        reserves.sort_unstable();
        reserves
            .into_iter()
            .take(AIRLIFT_CAPACITY)
            .map(|(_, id)| id)
            .collect()
    }

    pub fn flight_route(
        &self,
        owner: FactionId,
        plan: FlightPlan,
    ) -> Result<FlightRoute, FlightBlock> {
        let offer = self.flight_offer(owner, plan.airfield, plan.service)?;
        let (x, y) = plan.tile;
        if !self.map.in_bounds(x, y) {
            return Err(FlightBlock::OutsideMap);
        }
        let mut destination = Vec2::from_tile(x, y);
        let mut landing = None;
        match plan.service {
            AirService::Survey => {}
            AirService::Relief => {
                if self.visibility_at(owner, x, y) != Visibility::Visible {
                    return Err(FlightBlock::Unseen);
                }
                if !self.map.terrain_at(x, y).is_land() {
                    return Err(FlightBlock::NeedLand);
                }
            }
            AirService::Airlift => {
                let site = self
                    .landing_site(owner, destination)
                    .ok_or(FlightBlock::NoLandingSite)?;
                destination = site.center();
                landing = Some(site.id);
            }
        }
        if !offer.origin.within(destination, offer.range) {
            return Err(FlightBlock::OutOfRange);
        }
        if !self.factions[&owner].resources.can_afford(offer.price) {
            return Err(FlightBlock::InsufficientResources);
        }
        let distance = offer.origin.distance(destination) as u32;
        let travel_ticks =
            TICKS_PER_SECOND + (distance * TICKS_PER_SECOND).div_ceil(5 * FIXED_SCALE as u32);
        Ok(FlightRoute {
            origin: offer.origin,
            destination,
            travel_ticks,
            airfield: plan.airfield,
            service: plan.service,
            landing,
        })
    }

    pub fn landing_sites(&self, owner: FactionId) -> impl Iterator<Item = &Building> {
        self.buildings
            .values()
            .filter(move |b| self.accepts_airlift(owner, b))
    }

    fn landing_site(&self, owner: FactionId, at: Vec2) -> Option<&Building> {
        self.landing_sites(owner)
            .filter(|b| b.center().within(at, 2 * FIXED_SCALE))
            .min_by_key(|b| (at.distance_sq(b.center()), b.id))
    }

    pub(super) fn accepts_airlift(&self, owner: FactionId, b: &Building) -> bool {
        matches!(b.kind, BuildingKind::City | BuildingKind::Fort)
            && b.hp > 0
            && self.city_usable(b.id)
            && self.allied(owner, b.owner)
    }

    pub(in crate::sim) fn dispatch_flight(&mut self, owner: FactionId, plan: FlightPlan) {
        let Ok(route) = self.flight_route(owner, plan) else {
            return;
        };
        if !self
            .factions
            .get_mut(&owner)
            .is_some_and(|f| f.resources.spend(plan.service.price()))
        {
            return;
        }
        let mut passengers = Vec::new();
        if plan.service == AirService::Airlift {
            for id in self.boarding_party(owner, route.origin) {
                self.issue_order(id, Order::Idle, None);
                if let Some(unit) = self.units.remove(&id) {
                    passengers.push(unit);
                }
            }
        }
        self.flights.insert(
            plan.airfield,
            Flight {
                owner,
                service: plan.service,
                origin: route.origin,
                target: route.destination,
                landing: route.landing,
                passengers,
                started: self.tick,
                travel_ticks: route.travel_ticks,
            },
        );
    }
}
