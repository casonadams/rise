use super::chart_point;
use rise_core::{Building, EntityId, FactionId, UnitKind, World, sim::RouteOrder};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteMap {
    #[default]
    Network,
    Carrier(EntityId),
    Origin {
        carrier: EntityId,
        origin: EntityId,
    },
    Review(RouteOrder),
}

impl RouteMap {
    pub const fn carrier(self) -> Option<EntityId> {
        match self {
            Self::Network => None,
            Self::Carrier(unit) | Self::Origin { carrier: unit, .. } => Some(unit),
            Self::Review(order) => Some(order.carrier),
        }
    }

    pub const fn origin(self) -> Option<EntityId> {
        match self {
            Self::Network | Self::Carrier(_) => None,
            Self::Origin { origin, .. } => Some(origin),
            Self::Review(order) => Some(order.origin),
        }
    }

    pub const fn destination(self) -> Option<EntityId> {
        match self {
            Self::Network | Self::Carrier(_) | Self::Origin { .. } => None,
            Self::Review(order) => Some(order.destination),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hub {
    pub id: EntityId,
    pub kind: UnitKind,
    pub name: String,
    pub point: (f64, f64),
    pub label: Option<Nameplate>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nameplate {
    pub x: f64,
    pub y: f64,
    pub width: f64,
}

impl Nameplate {
    pub const HEIGHT: f64 = 20.;

    fn covers(self, (x, y): (f64, f64), radius: f64) -> bool {
        (x - self.x).abs() < self.width * 0.5 + radius
            && (y - self.y).abs() < Self::HEIGHT * 0.5 + radius
    }

    fn conflicts(self, hub: &Hub) -> bool {
        self.covers(hub.point, 11.)
            || hub.label.is_some_and(|other| {
                (other.y - self.y).abs() < Self::HEIGHT + 1.
                    && (self.x - other.x).abs() < (self.width + other.width) * 0.5 + 1.
            })
    }
}

impl Hub {
    pub fn title(stop: &Building) -> String {
        stop.city_name.map_or_else(
            || format!("Port {},{}", stop.tile.0, stop.tile.1),
            |name| name.to_string(),
        )
    }

    pub fn chart(world: &World, viewer: FactionId, side: f64) -> Vec<Self> {
        let step = (
            side / f64::from(world.map.width),
            side / f64::from(world.map.height),
        );
        let mut hubs = [UnitKind::Caravan, UnitKind::TradeShip]
            .into_iter()
            .flat_map(|kind| {
                world.trade_terminals(viewer, kind).map(move |b| Self {
                    id: b.id,
                    kind,
                    name: Self::title(b),
                    point: chart_point(b.center(), step),
                    label: None,
                })
            })
            .collect::<Vec<_>>();
        for i in 0..hubs.len() {
            hubs[i].label = hubs[i].place_name(&hubs, side);
        }
        hubs
    }

    fn place_name(&self, hubs: &[Self], side: f64) -> Option<Nameplate> {
        let width = 16. + self.name.chars().count() as f64 * 7.4;
        if side < width {
            return None;
        }
        let (u, v) = self.point;
        let reach = width * 0.5 + 16.;
        [
            (0., 26.),
            (0., -26.),
            (reach, 0.),
            (-reach, 0.),
            (0., 48.),
            (0., -48.),
            (reach, 26.),
            (-reach, 26.),
            (reach, -26.),
            (-reach, -26.),
        ]
        .into_iter()
        .map(|(dx, dy)| Nameplate {
            x: (u + dx).clamp(width * 0.5, side - width * 0.5),
            y: v + dy,
            width,
        })
        .find(|label| {
            label.y > 10. && label.y < side - 10. && !hubs.iter().any(|h| label.conflicts(h))
        })
    }
}

impl crate::IsoCamera {
    pub fn trade_hub(&self, world: &World, viewer: FactionId, at: (f32, f32)) -> Option<Hub> {
        if !matches!(self.map, crate::MapMode::Trade(_)) {
            return None;
        }
        let (left, top, side) = self.minimap_bounds();
        let point = (f64::from(at.0 - left), f64::from(at.1 - top));
        let distance = |hub: &Hub| (point.0 - hub.point.0).hypot(point.1 - hub.point.1);
        Hub::chart(world, viewer, side.into())
            .into_iter()
            .filter(|h| distance(h) <= 15. || h.label.is_some_and(|label| label.covers(point, 0.)))
            .min_by(|a, b| {
                let score = |h: &Hub| {
                    if h.label.is_some_and(|label| label.covers(point, 0.)) {
                        0.
                    } else {
                        distance(h)
                    }
                };
                score(a).total_cmp(&score(b))
            })
    }
}
