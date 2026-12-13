use super::{Delivery, Unit, World};
use crate::{BuildingKind, EntityId, FIXED_SCALE, FactionId, UnitKind, Vec2};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

pub const ROAD_SPEED_BONUS: i32 = 20;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub(in crate::sim) struct TradeHistory {
    deliveries: BTreeSet<Delivery>,
    // City positions and terrain are fixed. Ownership and security are checked at use time.
    #[serde(skip)]
    paths: OnceLock<BTreeMap<FactionId, Vec<TradeRoad>>>,
}

impl PartialEq for TradeHistory {
    fn eq(&self, other: &Self) -> bool {
        self.deliveries == other.deliveries
    }
}

impl Eq for TradeHistory {}

impl TradeHistory {
    pub(super) fn contains(&self, delivery: &Delivery) -> bool {
        self.deliveries.contains(delivery)
    }

    pub(super) fn record(&mut self, delivery: Delivery) -> bool {
        if !self.deliveries.insert(delivery) {
            return false;
        }
        self.paths.take();
        true
    }

    fn chart(&self, world: &World) -> BTreeMap<FactionId, Vec<TradeRoad>> {
        let mut roads = BTreeMap::<_, Vec<_>>::new();
        for &Delivery { owner, from, to } in &self.deliveries {
            if from >= to
                || !self.contains(&Delivery {
                    owner,
                    from: to,
                    to: from,
                })
            {
                continue;
            }
            if let Some(road) = TradeRoad::between(world, from, to) {
                roads.entry(owner).or_default().push(road);
            }
        }
        roads
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoadLink {
    Unavailable,
    Planned,
    Open,
}

#[derive(Clone, Debug)]
pub struct TradeRoad {
    pub origin: EntityId,
    pub destination: EntityId,
    path: Vec<Vec2>,
}

impl TradeRoad {
    fn between(world: &World, origin: EntityId, destination: EntityId) -> Option<Self> {
        let city = |id| {
            world
                .buildings
                .get(&id)
                .filter(|b| b.kind == BuildingKind::City)
        };
        let start = city(origin)?.center();
        let end = city(destination)?.center();
        let path = world.overland_path(start, end)?;
        Some(Self {
            origin,
            destination,
            path,
        })
    }

    pub fn links(&self, a: EntityId, b: EntityId) -> bool {
        self.origin == a.min(b) && self.destination == a.max(b)
    }

    pub fn segments(&self) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
        self.path.array_windows().map(|&[a, b]| (a, b))
    }

    pub fn contains(&self, position: Vec2) -> bool {
        self.segments().any(|(a, b)| near_segment(a, b, position))
    }

    fn active(&self, world: &World, owner: FactionId) -> bool {
        [self.origin, self.destination].into_iter().all(|id| {
            world
                .buildings
                .get(&id)
                .is_some_and(|site| world.terminal_valid(site, owner, UnitKind::Caravan))
        })
    }
}

fn near_segment(a: Vec2, b: Vec2, point: Vec2) -> bool {
    const RADIUS: i32 = FIXED_SCALE / 2;
    let delta = |p: Vec2| {
        (
            i64::from(p.x) - i64::from(a.x),
            i64::from(p.y) - i64::from(a.y),
        )
    };
    let (x, y) = delta(point);
    let (u, v) = delta(b);
    let projection = x * u + y * v;
    let length = a.distance_sq(b);
    if projection <= 0 {
        return point.within(a, RADIUS);
    }
    if projection >= length {
        return point.within(b, RADIUS);
    }
    let offset = i128::from(x * v - y * u);
    offset * offset <= i128::from(RADIUS).pow(2) * i128::from(length)
}

impl World {
    pub fn road_link(&self, owner: FactionId, from: EntityId, to: EntityId) -> RoadLink {
        let city = |id| {
            self.buildings
                .get(&id)
                .filter(|site| self.terminal_valid(site, owner, UnitKind::Caravan))
        };
        let (Some(a), Some(b)) = (city(from), city(to)) else {
            return RoadLink::Unavailable;
        };
        if from == to || !self.map.same_landmass(a.tile, b.tile) {
            return RoadLink::Unavailable;
        }
        if self.trade_roads(owner).any(|road| road.links(from, to)) {
            RoadLink::Open
        } else {
            RoadLink::Planned
        }
    }

    pub fn road_for(&self, unit: &Unit) -> Option<&TradeRoad> {
        if unit.kind.is_vessel() {
            return None;
        }
        self.road_at(unit.owner, unit.pos)
    }

    pub fn trade_roads(&self, owner: FactionId) -> impl Iterator<Item = &TradeRoad> {
        let history = &self.trade_arrivals;
        history
            .paths
            .get_or_init(|| history.chart(self))
            .get(&owner)
            .into_iter()
            .flatten()
            .filter(move |road| road.active(self, owner))
    }

    pub fn road_at(&self, owner: FactionId, position: Vec2) -> Option<&TradeRoad> {
        let (x, y) = position.to_tile();
        if self.map.owner_at(x, y) != Some(owner)
            || self.map.contested_at(x, y)
            || !self.map.is_passable(x, y)
        {
            return None;
        }
        self.trade_roads(owner).find(|road| road.contains(position))
    }
}
