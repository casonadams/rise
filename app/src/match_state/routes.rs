#[cfg(test)]
mod tests;

use super::{ClickKind, Inspection, MatchState, Pointer};
use rise_core::{
    EntityId, Order, UnitKind,
    sim::{INCOME_SECONDS, ROAD_SPEED_BONUS, RoadLink, RouteBlock, RouteOffer, RouteOrder, Unit},
};
use rise_render::{
    MapMode,
    overview::{Hub, RouteMap},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shipping {
    pub(crate) label: String,
    pub(crate) neighbors: Option<(EntityId, EntityId)>,
    pub(crate) status: String,
    pub(crate) instruction: String,
    pub(crate) confirm: Option<RouteOrder>,
}

impl MatchState {
    fn carriers(&self) -> impl Iterator<Item = &Unit> {
        self.world.trade_carriers(self.local_faction)
    }

    pub(super) fn trade_view(&self, draft: RouteMap) -> RouteMap {
        if self.carriers().any(|u| draft.carrier() == Some(u.id)) {
            return draft;
        }
        let selected = self.carriers().find(|u| self.selected.contains(&u.id));
        selected
            .or_else(|| self.carriers().next())
            .map_or(RouteMap::Network, |u| RouteMap::Carrier(u.id))
    }

    pub(super) fn shipping(&self) -> Option<Shipping> {
        let MapMode::Trade(draft) = self.camera.map else {
            return None;
        };
        let carrier = draft.carrier()?;
        let units = self.carriers().collect::<Vec<_>>();
        let index = units.iter().position(|unit| unit.id == carrier)?;
        let count = units.len();
        let unit = units[index];
        let label = format!("{}  {} / {count}", unit.kind.spec().label, index + 1);
        let neighbors = (count > 1).then(|| {
            (
                units[(index + count - 1) % count].id,
                units[(index + 1) % count].id,
            )
        });
        let status = self
            .current_route(unit)
            .unwrap_or_else(|| "No route assigned".into());
        let (instruction, confirm) = self.route_prompt(draft, unit.kind);
        Some(Shipping {
            label,
            neighbors,
            status,
            instruction,
            confirm,
        })
    }

    fn terminal_name(&self, id: EntityId) -> String {
        self.world
            .buildings
            .get(&id)
            .filter(|b| b.owner == self.local_faction)
            .map_or_else(|| "Lost stop".into(), Hub::title)
    }

    pub(super) fn current_route(&self, unit: &Unit) -> Option<String> {
        let Order::Trade(route) = unit.order else {
            return None;
        };
        let wealth = self.world.trade_output(unit)?;
        let stage = if route.leg.established() {
            "Active"
        } else {
            "Opening"
        };
        let a = self.terminal_name(route.origin);
        let b = self.terminal_name(route.destination);
        let road = self
            .world
            .road_link(unit.owner, route.origin, route.destination);
        Some(format!(
            "{stage}   {a} ↔ {b}   ·   +{wealth} Wealth / {INCOME_SECONDS}s{}",
            road_label(road)
        ))
    }

    fn route_prompt(&self, draft: RouteMap, kind: UnitKind) -> (String, Option<RouteOrder>) {
        let name = if kind == UnitKind::TradeShip {
            "harbor"
        } else {
            "city"
        };
        match draft {
            RouteMap::Network | RouteMap::Carrier(_) => {
                (format!("Choose a starting {name} to plan a route."), None)
            }
            RouteMap::Origin { origin, .. } => (
                format!(
                    "From {}   ·   Choose a second {name}.",
                    self.terminal_name(origin)
                ),
                None,
            ),
            RouteMap::Review(plan) => {
                let a = self.terminal_name(plan.origin);
                let b = self.terminal_name(plan.destination);
                let offer = self.world.route_offer(self.local_faction, plan);
                (
                    format!("{a} ↔ {b}   ·   {}", quote(offer)),
                    offer.ok().map(|_| plan),
                )
            }
        }
    }

    fn start_at(&self, hub: &Hub, draft: RouteMap) -> Option<RouteMap> {
        let unit = self
            .carriers()
            .filter(|u| u.kind == hub.kind)
            .min_by_key(|u| Some(u.id) != draft.carrier())?;
        if let (Some(carrier), Some(origin)) = (draft.carrier(), draft.origin())
            && carrier == unit.id
        {
            return Some(if origin == hub.id {
                RouteMap::Carrier(carrier)
            } else {
                RouteMap::Review(RouteOrder {
                    carrier,
                    origin,
                    destination: hub.id,
                })
            });
        }
        Some(RouteMap::Origin {
            carrier: unit.id,
            origin: hub.id,
        })
    }

    pub(super) fn hub_inspection(&self, at: (f32, f32), draft: RouteMap) -> Option<Inspection> {
        let hub = self.camera.trade_hub(&self.world, self.local_faction, at)?;
        let kind = hub.kind.spec().label;
        let (detail, hint, pointer) = match self.start_at(&hub, draft) {
            None => (
                format!("Train a {kind} to trade here."),
                "",
                Pointer::Blocked,
            ),
            Some(RouteMap::Origin { .. }) => (kind.into(), "Start route here", Pointer::Target),
            Some(RouteMap::Review(plan)) => {
                let offer = self.world.route_offer(self.local_faction, plan);
                let cursor = if offer.is_ok() {
                    Pointer::Target
                } else {
                    Pointer::Blocked
                };
                let hint = if draft.destination() == Some(hub.id) {
                    "Choose another stop to compare"
                } else {
                    "Review route"
                };
                (quote(offer), hint, cursor)
            }
            Some(RouteMap::Carrier(_) | RouteMap::Network) => {
                (kind.into(), "Clear starting point", Pointer::Select)
            }
        };
        Some(Inspection {
            title: hub.name,
            detail,
            hint: hint.into(),
            pointer,
        })
    }

    pub(super) fn choose_hub(&mut self, at: (f32, f32), click: ClickKind, draft: RouteMap) {
        if click == ClickKind::Order {
            self.show_map(MapMode::Trade(
                draft.carrier().map_or(RouteMap::Network, RouteMap::Carrier),
            ));
        } else if let Some(hub) = self.camera.trade_hub(&self.world, self.local_faction, at)
            && let Some(next) = self.start_at(&hub, draft)
        {
            self.show_map(MapMode::Trade(next));
        }
    }

    pub(crate) fn confirm_route(&mut self, plan: RouteOrder) {
        if self.camera.map == MapMode::Trade(RouteMap::Review(plan))
            && self.world.route_offer(self.local_faction, plan).is_ok()
        {
            self.pending_commands.push(plan.command());
            self.show_map(MapMode::Trade(RouteMap::Carrier(plan.carrier)));
        }
    }
}

fn road_label(road: RoadLink) -> String {
    match road {
        RoadLink::Unavailable => String::new(),
        RoadLink::Planned => {
            format!("   ·   Opens road on return (+{ROAD_SPEED_BONUS}% speed at home)")
        }
        RoadLink::Open => format!("   ·   Road open (+{ROAD_SPEED_BONUS}% speed at home)"),
    }
}

fn quote(offer: Result<RouteOffer, RouteBlock>) -> String {
    match offer {
        Ok(RouteOffer {
            wealth,
            arrivals,
            road,
        }) => {
            let mut value = format!("+{wealth} Wealth / {INCOME_SECONDS}s");
            if arrivals > 0 {
                value.push_str(&format!("   ·   +{arrivals} on first deliveries"));
            }
            value.push_str(&road_label(road));
            value
        }
        Err(RouteBlock::Carrier) => "Carrier unavailable".into(),
        Err(RouteBlock::Same) => "Choose two different stops".into(),
        Err(RouteBlock::Unavailable) => "One of these stops is unavailable".into(),
        Err(RouteBlock::Current) => "Already on this route".into(),
        Err(RouteBlock::Taken) => "Another carrier runs this route".into(),
    }
}
