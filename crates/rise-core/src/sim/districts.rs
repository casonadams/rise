use super::{Building, Faction, OPENING_INCOME_RATE, RatePeriod, World, production_rate};
use crate::{BuildingKind, EntityId, FIXED_SCALE, FactionId, Order};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Improvement {
    pub building: BuildingKind,
    pub workplace: BuildingKind,
    pub bonus_percent: i32,
}

impl BuildingKind {
    pub fn one_per_city(self) -> bool {
        matches!(self, Self::Market | Self::Airfield) || Improvement::for_building(self).is_some()
    }
}

impl Improvement {
    pub const ALL: [Self; 3] = [
        Self {
            building: BuildingKind::Granary,
            workplace: BuildingKind::Farm,
            bonus_percent: 50,
        },
        Self {
            building: BuildingKind::LumberMill,
            workplace: BuildingKind::Woodcutter,
            bonus_percent: 50,
        },
        Self {
            building: BuildingKind::Smelter,
            workplace: BuildingKind::Mine,
            bonus_percent: 50,
        },
    ];

    fn improved_rate(self, base: i32) -> i32 {
        base * (100 + self.bonus_percent) / 100
    }

    fn output(self, faction: &Faction, producers: usize) -> Option<DistrictOutput> {
        let (kind, base, period) = if let Some(resource) = self.workplace.worker_resource() {
            (resource, OPENING_INCOME_RATE, RatePeriod::Window)
        } else {
            let (kind, amount) = self.workplace.spec().passive_yield?;
            (kind, amount, RatePeriod::Second)
        };
        let total = |rate| production_rate(faction, kind, rate, period) * producers as i32;
        Some(DistrictOutput {
            kind,
            baseline: total(base),
            enhanced: total(self.improved_rate(base)),
        })
    }

    pub fn for_building(kind: BuildingKind) -> Option<Self> {
        Self::ALL.into_iter().find(|spec| spec.building == kind)
    }

    pub(crate) fn for_workplace(kind: BuildingKind) -> Option<Self> {
        Self::ALL.into_iter().find(|spec| spec.workplace == kind)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DistrictSite {
    Outside,
    Reserved(EntityId),
    Available(EntityId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DistrictOutput {
    pub kind: crate::ResourceKind,
    pub baseline: i32,
    pub enhanced: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DistrictEffect {
    pub output: DistrictOutput,
    pub city: Option<EntityId>,
    pub control: Option<super::CityStatus>,
    pub improvement: Improvement,
    pub active: bool,
    pub producers: usize,
}

impl DistrictEffect {
    pub const fn owned_city(self) -> Option<EntityId> {
        if self.control.is_some() {
            self.city
        } else {
            None
        }
    }
}

impl World {
    pub fn economic_city_for(
        &self,
        owner: FactionId,
        kind: BuildingKind,
        tile: (i32, i32),
    ) -> Option<EntityId> {
        if kind != BuildingKind::City {
            self.nearby_city(owner, tile)
        } else {
            None
        }
    }

    pub fn district_site(
        &self,
        owner: FactionId,
        kind: BuildingKind,
        tile: (i32, i32),
    ) -> DistrictSite {
        if !self.map.in_bounds(tile.0, tile.1) {
            return DistrictSite::Outside;
        }
        let Some(city) = self.economic_city_for(owner, kind, tile) else {
            return DistrictSite::Outside;
        };
        if kind.one_per_city() && self.district_reserved(owner, kind, city) {
            DistrictSite::Reserved(city)
        } else {
            DistrictSite::Available(city)
        }
    }

    fn active_improvement(
        &self,
        owner: FactionId,
        city: Option<EntityId>,
        spec: Improvement,
    ) -> bool {
        let Some(city) = city else { return false };
        self.cities(owner).any(|b| b.id == city && b.hp > 0)
            && self.buildings.values().any(|b| {
                b.owner == owner
                    && b.economic_city == Some(city)
                    && b.kind == spec.building
                    && b.hp > 0
            })
    }

    pub(super) fn workplace_rate(&self, workplace: &Building, base: i32) -> i32 {
        Improvement::for_workplace(workplace.kind)
            .filter(|&spec| self.active_improvement(workplace.owner, workplace.economic_city, spec))
            .map_or(base, |spec| spec.improved_rate(base))
    }

    pub(super) fn worker_in_reach(&self, worker: &super::Unit, pos: crate::Vec2) -> bool {
        !self.embarked(worker) && worker.pos.within(pos, FIXED_SCALE)
    }

    pub(super) fn producing(&self, workplace: &Building) -> usize {
        if workplace.hp <= 0 {
            return 0;
        }
        if workplace.kind.spec().passive_yield.is_some() {
            return 1;
        }
        self.units
            .values()
            .filter(|worker| {
                worker.owner == workplace.owner
                    && worker.order == Order::Work(workplace.id)
                    && self.worker_in_reach(worker, workplace.center())
            })
            .count()
    }

    pub fn district_effect(&self, id: EntityId) -> Option<DistrictEffect> {
        let building = self.buildings.get(&id)?;
        let improvement = Improvement::for_building(building.kind)
            .or_else(|| Improvement::for_workplace(building.kind))?;
        self.describe_district(building, building.economic_city, improvement)
    }

    pub fn projected_district(&self, city: EntityId, kind: BuildingKind) -> Option<DistrictEffect> {
        let building = self
            .buildings
            .get(&city)
            .filter(|b| b.kind == BuildingKind::City)?;
        self.describe_district(building, Some(city), Improvement::for_building(kind)?)
    }

    fn describe_district(
        &self,
        building: &Building,
        city: Option<EntityId>,
        improvement: Improvement,
    ) -> Option<DistrictEffect> {
        let producers = self
            .buildings
            .values()
            .filter(|b| {
                b.owner == building.owner
                    && b.kind == improvement.workplace
                    && b.economic_city == city
                    && (city.is_some() || b.id == building.id)
            })
            .map(|b| self.producing(b))
            .sum();
        Some(DistrictEffect {
            output: improvement.output(self.factions.get(&building.owner)?, producers)?,
            city,
            control: city
                .filter(|id| {
                    self.buildings
                        .get(id)
                        .is_some_and(|b| b.owner == building.owner)
                })
                .and_then(|id| self.city_status(id)),
            improvement,
            producers,
            active: self.active_improvement(building.owner, city, improvement),
        })
    }
}

#[cfg(test)]
mod tests;
