mod roads;
pub(super) use roads::TradeHistory;
pub use roads::{ROAD_SPEED_BONUS, RoadLink, TradeRoad};
mod routes;
#[cfg(test)]
mod routes_tests;
pub use routes::{RouteBlock, RouteOffer, RouteOrder};

use super::{ECONOMY_INTERVAL, Unit, World, credit_income, rate_amount};
use crate::types::{
    BuildingKind, EntityId, FactionId, Order, ResourceKind, TradeLeg, TradeRoute, UnitKind,
};

pub(super) const MARKET_WEALTH_RATE: i32 = 10;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
struct Delivery {
    owner: FactionId,
    from: EntityId,
    to: EntityId,
}

impl World {
    fn terminal_valid(&self, b: &super::Building, owner: FactionId, kind: UnitKind) -> bool {
        b.owner == owner
            && b.hp > 0
            && Some(b.kind) == kind.trade_terminal()
            && self.city_usable(b.id)
    }

    pub fn trade_terminals(
        &self,
        owner: FactionId,
        kind: UnitKind,
    ) -> impl Iterator<Item = &super::Building> {
        self.buildings
            .values()
            .filter(move |b| self.terminal_valid(b, owner, kind))
    }

    fn stopover(&self, unit: &Unit, id: EntityId) -> Option<crate::Vec2> {
        let site = self
            .buildings
            .get(&id)
            .filter(|b| self.terminal_valid(b, unit.owner, unit.kind))?;
        if site.kind == BuildingKind::Harbor {
            let (x, y) = self.map.landing(site.tile)?;
            Some(crate::Vec2::from_tile(x, y))
        } else {
            Some(site.center())
        }
    }

    pub(super) fn can_train_route(&self, owner: FactionId, kind: UnitKind) -> bool {
        let cities = self.trade_terminals(owner, kind).count();
        let pairs = cities * cities.saturating_sub(1) / 2;
        let limit = 1 + usize::from(self.factions[&owner].tech.commerce);
        self.unit_commitments(owner, kind) < pairs.min(limit)
    }

    pub(super) fn start_trade(&mut self, unit: &Unit) {
        if let Some(route) = self.available_route(unit)
            && let Some(caravan) = self.units.get_mut(&unit.id)
        {
            caravan.order = Order::Trade(route);
        }
    }

    fn available_route(&self, unit: &Unit) -> Option<TradeRoute> {
        let cities = self.trade_terminals(unit.owner, unit.kind);
        cities
            .flat_map(|origin| {
                self.trade_terminals(unit.owner, unit.kind)
                    .filter(move |city| city.id != origin.id)
                    .map(move |destination| (origin, destination))
            })
            .filter(|(a, b)| self.route_operator(unit.owner, a.id, b.id).is_none())
            .min_by_key(|(a, b)| (a.center().distance_sq(unit.pos), a.id, b.id))
            .map(|(a, b)| TradeRoute {
                origin: a.id,
                destination: b.id,
                leg: TradeLeg::Approach,
            })
    }

    pub fn trade_carriers(&self, owner: FactionId) -> impl Iterator<Item = &Unit> {
        self.units.values().filter(move |unit| {
            unit.owner == owner && unit.hp > 0 && unit.kind.trade_terminal().is_some()
        })
    }

    fn route_operator(&self, owner: FactionId, a: EntityId, b: EntityId) -> Option<EntityId> {
        self.trade_carriers(owner).find(|unit| {
            matches!(unit.order, Order::Trade(route)
                if (route.origin, route.destination) == (a, b) || (route.origin, route.destination) == (b, a))
        }).map(|unit|unit.id)
    }

    pub fn trade_output(&self, unit: &Unit) -> Option<i32> {
        let Order::Trade(route) = unit.order else {
            return None;
        };
        self.trade_destination(unit)?;
        Some(self.trade_rate(unit.owner, route))
    }

    fn trade_rate(&self, owner: FactionId, route: TradeRoute) -> i32 {
        let base = self.route_yield(owner, route);
        self.factions[&owner].trade_yield(ResourceKind::Wealth, base)
    }

    fn route_yield(&self, owner: FactionId, route: TradeRoute) -> i32 {
        let start = self.buildings.get(&route.origin);
        if let (Some(port), Some(end)) = (start, self.buildings.get(&route.destination))
            && port.kind == BuildingKind::Harbor
        {
            return 12 + (port.center().distance(end.center()) / crate::FIXED_SCALE).min(38);
        }
        let infrastructure = self
            .buildings
            .values()
            .filter(|b| b.owner == owner && b.kind != BuildingKind::City)
            .filter_map(|b| self.nearby_city(owner, b.tile))
            .filter(|city| *city == route.origin || *city == route.destination)
            .count();
        2 + infrastructure as i32
    }

    pub fn trade_destination(&self, unit: &Unit) -> Option<crate::Vec2> {
        let Order::Trade(route) = unit.order else {
            return None;
        };
        let origin = self.stopover(unit, route.origin)?;
        let destination = self.stopover(unit, route.destination)?;
        Some(match route.leg {
            TradeLeg::Approach | TradeLeg::FirstReturn | TradeLeg::Inbound => origin,
            TradeLeg::FirstOutbound | TradeLeg::Outbound => destination,
        })
    }

    pub(super) fn step_trade(&mut self, unit: &Unit, mut route: TradeRoute) {
        let Some(target) = self.trade_destination(unit) else {
            if let Some(caravan) = self.units.get_mut(&unit.id) {
                caravan.order = Order::Idle;
            }
            return;
        };
        if route.leg.established() && self.tick.0.is_multiple_of(ECONOMY_INTERVAL) {
            self.credit_route(unit.owner, route);
        }
        if !self.advance_toward(unit, target) {
            return;
        }
        self.credit_first_delivery(unit.owner, route);
        route.leg = route.leg.next();
        if let Some(caravan) = self.units.get_mut(&unit.id) {
            caravan.order = Order::Trade(route);
        }
    }

    fn credit_route(&mut self, owner: FactionId, route: TradeRoute) {
        let rate = self.trade_rate(owner, route);
        if let Some(faction) = self.factions.get_mut(&owner) {
            credit_income(
                faction,
                &mut self.income,
                ResourceKind::Wealth,
                rate_amount(rate, self.tick),
                self.tick,
            );
        }
    }

    fn credit_first_delivery(&mut self, owner: FactionId, route: TradeRoute) {
        let (from, to) = match route.leg {
            TradeLeg::FirstOutbound => (route.origin, route.destination),
            TradeLeg::FirstReturn => (route.destination, route.origin),
            TradeLeg::Approach | TradeLeg::Inbound | TradeLeg::Outbound => return,
        };
        if let Some(faction) = self.factions.get_mut(&owner)
            && self.trade_arrivals.record(Delivery { owner, from, to })
        {
            faction.resources.wealth += arrival_bonus(faction);
        }
    }
}

fn arrival_bonus(faction: &crate::Faction) -> i32 {
    10 * (1 + i32::from(faction.tech.commerce))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, TICKS_PER_SECOND};

    #[test]
    fn reassigning_a_caravan_cannot_collect_duplicate_first_arrival_grants() {
        let mut world = World::new_skirmish(7, &["Rome"]);
        let owner = FactionId(0);
        let start = world.cities(owner).next().unwrap().center();
        world.spawn_building(owner, BuildingKind::City, (14, 8));
        let caravan = world.spawn_unit(owner, UnitKind::Caravan, start);
        let before = world.factions[&owner].resources.wealth;
        let mut trips = 0;
        for _ in 0..30 * TICKS_PER_SECOND {
            world.step(&[]);
            let unit = &world.units[&caravan];
            if matches!(unit.order,Order::Trade(route) if route.leg==TradeLeg::Outbound)
                && unit.pos == start
            {
                trips += 1;
                world.apply_command(
                    owner,
                    &Command::Move {
                        units: vec![caravan],
                        target: start,
                    },
                );
            }
        }
        assert!(trips > 1);
        let gross = world.factions[&owner].resources.wealth - before;
        let earned = world.commerce_income(owner)[ResourceKind::Wealth as usize].earned;
        assert_eq!(gross - earned, 20);
    }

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
        world.credit_first_delivery(owner, route);
        assert_eq!(world.factions[&owner].resources.wealth - wealth, 10);
        assert_eq!(
            world.commerce_income(owner)[ResourceKind::Wealth as usize].earned,
            0
        );
        route.leg = TradeLeg::Outbound;
        world.tick = crate::Tick(30 * ECONOMY_INTERVAL);
        world.credit_route(owner, route);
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
