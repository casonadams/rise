use super::{Delivery, RoadLink, TradeLeg, TradeRoute, World, arrival_bonus};
use crate::{Command, EntityId, FactionId, ManagementOrder, Order};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteOrder {
    pub carrier: EntityId,
    pub origin: EntityId,
    pub destination: EntityId,
}

impl RouteOrder {
    pub const fn command(self) -> Command {
        Command::Manage(ManagementOrder::Route(self))
    }

    pub(super) const fn route(self) -> TradeRoute {
        TradeRoute {
            origin: self.origin,
            destination: self.destination,
            leg: TradeLeg::Approach,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteBlock {
    Carrier,
    Same,
    Unavailable,
    Current,
    Taken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RouteOffer {
    pub wealth: i32,
    pub arrivals: i32,
    pub road: RoadLink,
}

impl World {
    pub fn route_offer(
        &self,
        owner: FactionId,
        plan: RouteOrder,
    ) -> Result<RouteOffer, RouteBlock> {
        let unit = self
            .units
            .get(&plan.carrier)
            .filter(|u| u.owner == owner && u.hp > 0 && u.kind.trade_terminal().is_some())
            .ok_or(RouteBlock::Carrier)?;
        let (a, b) = (plan.origin, plan.destination);
        if a == b {
            return Err(RouteBlock::Same);
        }
        if self.stopover(unit, a).is_none() || self.stopover(unit, b).is_none() {
            return Err(RouteBlock::Unavailable);
        }
        if let Some(carrier) = self.route_operator(owner, a, b) {
            return Err(if carrier == plan.carrier {
                RouteBlock::Current
            } else {
                RouteBlock::Taken
            });
        }
        let arrivals = [(a, b), (b, a)]
            .into_iter()
            .filter(|&(from, to)| !self.trade_arrivals.contains(&Delivery { owner, from, to }))
            .count() as i32;
        Ok(RouteOffer {
            wealth: self.trade_rate(owner, plan.route()),
            road: self.road_link(owner, a, b),
            arrivals: arrivals * arrival_bonus(&self.factions[&owner]),
        })
    }

    pub(in crate::sim) fn assign_route(&mut self, owner: FactionId, plan: RouteOrder) {
        if self.route_offer(owner, plan).is_ok() {
            self.issue_order(plan.carrier, Order::Trade(plan.route()), None);
        }
    }
}
