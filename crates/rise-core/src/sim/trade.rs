use super::{ECONOMY_INTERVAL, Unit, World, credit_income, rate_amount};
use crate::types::{
    BuildingKind, EntityId, FactionId, Order, ResourceKind, TradeLeg, TradeRoute, UnitKind,
};

pub(super) const MARKET_WEALTH_RATE: i32 = 10;

impl World {
    pub(super) fn can_train_caravan(&self, owner: FactionId) -> bool {
        let cities = self.city_count(owner);
        let pairs = cities * cities.saturating_sub(1) / 2;
        let limit = 1 + usize::from(self.factions[&owner].tech.commerce);
        self.unit_commitments(owner, UnitKind::Caravan) < pairs.min(limit)
    }

    pub(super) fn start_trade(&mut self, unit: &Unit) {
        if let Some(route) = self.available_route(unit)
            && let Some(caravan) = self.units.get_mut(&unit.id)
        {
            caravan.order = Order::Trade(route);
        }
    }

    fn available_route(&self, unit: &Unit) -> Option<TradeRoute> {
        let cities = self.cities(unit.owner);
        cities
            .flat_map(|origin| {
                self.cities(unit.owner)
                    .filter(move |city| city.id != origin.id)
                    .map(move |destination| (origin, destination))
            })
            .filter(|(a, b)| !self.route_in_use(unit.owner, a.id, b.id))
            .min_by_key(|(a, b)| (a.center().distance_sq(unit.pos), a.id, b.id))
            .map(|(a, b)| TradeRoute {
                origin: a.id,
                destination: b.id,
                leg: TradeLeg::Approach,
            })
    }

    fn route_in_use(&self, owner: FactionId, a: EntityId, b: EntityId) -> bool {
        self.units.values().any(|unit| {
            unit.owner == owner && matches!(unit.order, Order::Trade(route)
                if (route.origin, route.destination) == (a, b) || (route.origin, route.destination) == (b, a))
        })
    }

    fn trade_rate(&self, owner: FactionId, route: TradeRoute) -> i32 {
        let infrastructure = self
            .buildings
            .values()
            .filter(|b| b.owner == owner && b.kind != BuildingKind::City)
            .filter_map(|b| self.nearby_city(owner, b.tile))
            .filter(|city| *city == route.origin || *city == route.destination)
            .count();
        2 + infrastructure as i32
    }

    pub(super) fn step_trade(&mut self, unit: &Unit, mut route: TradeRoute) {
        let friendly_city = |id| {
            self.buildings.get(&id).filter(|b| {
                b.owner == unit.owner && b.kind == BuildingKind::City && self.city_usable(id)
            })
        };
        let (Some(origin), Some(destination)) = (
            friendly_city(route.origin),
            friendly_city(route.destination),
        ) else {
            if let Some(caravan) = self.units.get_mut(&unit.id) {
                caravan.order = Order::Idle;
            }
            return;
        };
        let target = match route.leg {
            TradeLeg::Approach | TradeLeg::FirstReturn | TradeLeg::Inbound => origin.center(),
            TradeLeg::FirstOutbound | TradeLeg::Outbound => destination.center(),
        };
        let next = unit.pos.step_toward(target, self.effective_speed(unit));
        self.settle_trade_income(unit.owner, route, next == target);
        if next == target {
            route.leg = match route.leg {
                TradeLeg::Approach => TradeLeg::FirstOutbound,
                TradeLeg::FirstOutbound => TradeLeg::FirstReturn,
                TradeLeg::FirstReturn | TradeLeg::Inbound => TradeLeg::Outbound,
                TradeLeg::Outbound => TradeLeg::Inbound,
            };
        }
        if let Some(caravan) = self.units.get_mut(&unit.id) {
            caravan.pos = next;
            caravan.order = Order::Trade(route);
        }
    }

    fn settle_trade_income(&mut self, owner: FactionId, route: TradeRoute, arrived: bool) {
        let rate = if matches!(route.leg, TradeLeg::Outbound | TradeLeg::Inbound)
            && self.tick.0.is_multiple_of(ECONOMY_INTERVAL)
        {
            self.trade_rate(owner, route)
        } else {
            0
        };
        if let Some(faction) = self.factions.get_mut(&owner) {
            if rate > 0 {
                credit_income(
                    faction,
                    &mut self.income,
                    ResourceKind::Wealth,
                    rate_amount(rate, self.tick),
                    self.tick,
                );
            }
            if arrived && matches!(route.leg, TradeLeg::FirstOutbound | TradeLeg::FirstReturn) {
                faction.resources.wealth += 10 * (1 + i32::from(faction.tech.commerce));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, TICKS_PER_SECOND};

    #[test]
    fn arrival_grants_bypass_recurring_income_accounting() {
        let mut world = World::new_skirmish(7, &["Rome"]);
        let owner = FactionId(0);
        let city = world
            .buildings
            .values()
            .find(|b| b.kind == BuildingKind::City)
            .unwrap()
            .id;
        let mut route = TradeRoute {
            origin: city,
            destination: city,
            leg: TradeLeg::FirstOutbound,
        };
        let wealth = world.factions[&owner].resources.wealth;
        world.settle_trade_income(owner, route, true);
        assert_eq!(world.factions[&owner].resources.wealth - wealth, 10);
        assert_eq!(
            world.commerce_income(owner)[ResourceKind::Wealth as usize].earned,
            0
        );
        route.leg = TradeLeg::Outbound;
        world.tick = crate::Tick(30 * ECONOMY_INTERVAL);
        world.settle_trade_income(owner, route, false);
        assert!(world.commerce_income(owner)[ResourceKind::Wealth as usize].earned > 0);
    }

    #[test]
    fn domestic_route_requires_two_cities_and_keeps_earning_after_setup() {
        let mut world = World::new_skirmish(7, &["Rome"]);
        let owner = FactionId(0);
        // Keep this route-yield test below the commerce ceiling.
        world.factions.get_mut(&owner).unwrap().tech.commerce = 7;
        let market = world.spawn_building(owner, BuildingKind::Market, (8, 11));
        let train = Command::Train {
            building: market,
            kind: UnitKind::Caravan,
        };
        world.step(&[(owner, train.clone())]);
        assert!(world.buildings[&market].queue.is_empty());

        let second = world.spawn_building(owner, BuildingKind::City, (14, 8));
        let mut control = world.clone();
        world.step(&[(owner, train.clone()), (owner, train)]);
        control.step(&[]);
        assert_eq!(world.buildings[&market].queue.len(), 1);
        for _ in 0..30 * TICKS_PER_SECOND {
            world.step(&[]);
            control.step(&[]);
        }
        let caravan = world
            .units
            .values()
            .find(|unit| unit.kind == UnitKind::Caravan)
            .unwrap()
            .id;
        let before =
            world.factions[&owner].resources.wealth - control.factions[&owner].resources.wealth;
        assert!(before >= 40);
        for _ in 0..30 * TICKS_PER_SECOND {
            world.step(&[]);
            control.step(&[]);
        }
        let after =
            world.factions[&owner].resources.wealth - control.factions[&owner].resources.wealth;
        assert_eq!(after - before, 8);
        world.buildings.remove(&second);
        world.step(&[]);
        assert_eq!(world.units[&caravan].order, Order::Idle);
    }
}
