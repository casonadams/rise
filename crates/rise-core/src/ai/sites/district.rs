use super::{Planner, nearby};
use crate::{
    Building, BuildingKind, FIXED_SCALE, Vec2,
    sim::{CITY_ECONOMIC_RADIUS, Improvement},
};
use std::cmp::Reverse;

type Tile = (i32, i32);

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
enum Benefit {
    Duplicate,
    NewService,
    Growth(usize),
    SharedSmelter,
    EnhancedWorkplace,
    Improve(usize),
}

impl Planner<'_> {
    pub(super) fn district_tile(&self, kind: BuildingKind) -> Option<Tile> {
        let owner = self.faction.id;
        let mut cities = self
            .world
            .buildings
            .values()
            .filter(|b| b.owner == owner && b.kind == BuildingKind::City)
            .filter_map(|city| Some((self.benefit(city, kind)?, city)))
            .collect::<Vec<_>>();
        cities.sort_unstable_by_key(|&(benefit, city)| (Reverse(benefit), city.id));
        if cities.first()?.0 == Benefit::Duplicate && self.city_due_next_turn() {
            return None;
        }
        let deposits = self
            .world
            .known_deposits(owner)
            .filter(|d| d.remaining != Some(0))
            .map(|d| d.pos.to_tile())
            .chain(self.world.discovered_oil(owner))
            .collect::<Vec<_>>();
        cities
            .into_iter()
            .find_map(|(_, city)| self.district_plot(city, kind, &deposits))
    }

    fn city_due_next_turn(&self) -> bool {
        self.world.building_work(self.faction.id).any(|work| {
            work.kind == BuildingKind::City
                && work.on_site > 0
                && u64::from(work.ticks_left) <= crate::ai::DECISION_TICKS
        })
    }

    fn benefit(&self, city: &Building, kind: BuildingKind) -> Option<Benefit> {
        let growth = self.world.city_development(city.id)?;
        let present = growth.includes(kind);
        if present && kind.one_per_city() {
            return None;
        }
        if let Some(projection) = self.world.projected_district(city.id, kind) {
            return (projection.producers > 0).then_some(Benefit::Improve(projection.producers));
        }
        let enhanced =
            Improvement::for_workplace(kind).is_some_and(|spec| growth.includes(spec.building));
        Some(if enhanced {
            Benefit::EnhancedWorkplace
        } else if present && kind == BuildingKind::Mine {
            Benefit::SharedSmelter
        } else if present {
            Benefit::Duplicate
        } else if growth.tier().next().is_some() {
            Benefit::Growth(growth.variety())
        } else {
            Benefit::NewService
        })
    }

    fn district_plot(
        &self,
        city: &Building,
        kind: BuildingKind,
        deposits: &[Tile],
    ) -> Option<Tile> {
        let owner = self.faction.id;
        nearby(city.tile, CITY_ECONOMIC_RADIUS / FIXED_SCALE)
            .filter(|&(x, y)| {
                city.center()
                    .within(Vec2::from_tile(x, y), CITY_ECONOMIC_RADIUS)
            })
            .filter(|&tile| {
                self.safe_site(kind, tile)
                    && self.world.economic_city_for(owner, kind, tile) == Some(city.id)
            })
            .min_by_key(|&tile| {
                let position = Vec2::from_tile(tile.0, tile.1);
                let capacity = self
                    .world
                    .workplace_capacity(kind, tile)
                    .unwrap_or_default();
                (
                    deposits.contains(&tile),
                    Reverse(capacity),
                    (kind == BuildingKind::Mine)
                        .then(|| self.world.site_cost(owner, kind, tile).timber),
                    self.crowded(position),
                    position.distance_sq(city.center()),
                )
            })
    }

    fn crowded(&self, position: Vec2) -> bool {
        let owner = self.faction.id;
        self.world
            .buildings
            .values()
            .filter(|b| b.owner == owner)
            .map(Building::center)
            .chain(
                self.world
                    .construction_sites(owner)
                    .map(|(_, (x, y), _)| Vec2::from_tile(x, y)),
            )
            .any(|other| position.distance_sq(other) < i64::from(3 * FIXED_SCALE).pow(2))
    }
}
