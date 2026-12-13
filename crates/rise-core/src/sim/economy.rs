use super::{Building, Faction, OPENING_INCOME_RATE, RatePeriod, Unit, World, production_rate};
use crate::{
    BuildingKind, EntityId, FactionId, MerchantDeployment, Order, RareKind, ResourceKind, Resources,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupplyRate {
    Regular(i32),
    Gathering,
    Starting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IncomeSource {
    pub id: EntityId,
    pub district: Option<EntityId>,
    pub rate: SupplyRate,
}

impl World {
    pub(super) fn building_rates(&self, building: &Building) -> Resources {
        let faction = &self.factions[&building.owner];
        let mut rates = Resources::default();
        if building.kind == BuildingKind::City {
            for resource in [ResourceKind::Food, ResourceKind::Timber] {
                rates.add_kind(
                    resource,
                    production_rate(faction, resource, OPENING_INCOME_RATE, RatePeriod::Window),
                );
            }
        }
        if building.kind == BuildingKind::Market {
            let wealth = ResourceKind::Wealth;
            rates.add_kind(
                wealth,
                faction
                    .nation
                    .yield_rate(wealth, super::trade::MARKET_WEALTH_RATE),
            );
        }
        if let Some(wonder) = building.wonder {
            rates.add_kind(ResourceKind::Wealth, faction.wonder_benefits(wonder).wealth);
            if let Some(support) = self.wonder_forecast(building.owner, wonder) {
                rates.add_kind(support.resource, support.income);
            }
        }
        if let Some((kind, base)) = building.kind.spec().passive_yield {
            let rate = self.workplace_rate(building, base);
            rates.add_kind(
                kind,
                production_rate(faction, kind, rate, RatePeriod::Second),
            );
        }
        rates
    }

    pub fn income_sources(
        &self,
        owner: FactionId,
        kind: ResourceKind,
    ) -> impl Iterator<Item = IncomeSource> + '_ {
        let buildings = self
            .buildings
            .values()
            .filter(move |b| b.owner == owner && self.city_usable(b.id))
            .filter_map(move |b| self.building_source(b, kind));
        let units = self
            .units
            .values()
            .filter(move |u| u.owner == owner && u.hp > 0)
            .filter_map(move |u| {
                Some(IncomeSource {
                    id: u.id,
                    district: None,
                    rate: self.unit_output(u, kind)?,
                })
            });
        buildings
            .chain(units)
            .chain(self.landmark_sources(owner, kind))
    }

    fn building_source(&self, b: &Building, kind: ResourceKind) -> Option<IncomeSource> {
        let rate = if b.kind.worker_resource() == Some(kind) {
            let amount = self.workplace_rate(b, OPENING_INCOME_RATE);
            let rate = production_rate(&self.factions[&b.owner], kind, amount, RatePeriod::Window);
            rate * self.producing(b) as i32
        } else {
            let mut rate = self.building_rates(b).amount(kind);
            if b.kind == BuildingKind::City
                && let Some((resource, bonus)) = self.pact_income(b.owner, b.id)
                && resource == kind
            {
                rate += bonus;
            }
            if rate == 0 {
                return None;
            }
            rate
        };
        let city = b.district_center();
        Some(IncomeSource {
            id: b.id,
            district: city.filter(|&id| {
                self.buildings
                    .get(&id)
                    .is_some_and(|city| city.owner == b.owner)
            }),
            rate: SupplyRate::Regular(rate),
        })
    }

    fn unit_output(&self, unit: &Unit, kind: ResourceKind) -> Option<SupplyRate> {
        let faction = self.factions.get(&unit.owner)?;
        match unit.order {
            Order::Trade(route) if kind == ResourceKind::Wealth => {
                let rate = self.trade_output(unit)?;
                Some(SupplyRate::from(route.leg.established().then_some(rate)))
            }
            Order::Fish(shoal) if kind == ResourceKind::Food => Some(SupplyRate::from(
                (unit.pos == shoal).then(|| faction.fishing_rate()),
            )),
            Order::DeployMerchant { site, deployment } => {
                let rare = self.rare_sites.get(&site)?.kind;
                rare.production(faction.age, faction.nation)
                    .find(|&k| k == kind)?;
                Some(SupplyRate::from(
                    (deployment == MerchantDeployment::Trading)
                        .then(|| faction.merchant_rate(kind)),
                ))
            }
            Order::Gather(id) => self
                .known_deposits(unit.owner)
                .any(|node| node.id == id && node.kind == kind)
                .then_some(SupplyRate::Gathering),
            Order::Idle
            | Order::Duty(_)
            | Order::MoveTo(_)
            | Order::Attack(_)
            | Order::Work(_)
            | Order::Construct
            | Order::Garrison { .. }
            | Order::AttackMove { .. }
            | Order::Trade(_)
            | Order::Fish(_) => None,
        }
    }
}

impl Faction {
    pub(super) fn merchant_rate(&self, kind: ResourceKind) -> i32 {
        self.trade_yield(kind, RareKind::RATE)
    }

    pub(super) fn trade_yield(&self, kind: ResourceKind, base: i32) -> i32 {
        let rate = self.nation.yield_rate(kind, base);
        if self.council.has(super::Law::TradeBanks) {
            rate * (100 + super::Law::TRADE_BONUS) / 100
        } else {
            rate
        }
    }
}

impl SupplyRate {
    pub const fn regular(self) -> Option<i32> {
        match self {
            Self::Regular(rate) => Some(rate),
            Self::Starting | Self::Gathering => None,
        }
    }
}

impl From<Option<i32>> for SupplyRate {
    fn from(rate: Option<i32>) -> Self {
        rate.map_or(Self::Starting, Self::Regular)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Nation, TICKS_PER_SECOND,
        sim::{INCOME_SECONDS, Landscape, Opening, Skirmish},
    };

    #[test]
    fn current_producers_reconcile_with_a_full_window_of_credited_and_withheld_income() {
        let owner = FactionId(0);
        for nation in [Nation::Egypt, Nation::Greece, Nation::Persia] {
            let settings = Skirmish::new(Landscape::Woodlands, Opening::Industrial);
            let mut world =
                World::new_game(87, &[("Home", nation), ("Away", Nation::Rome)], settings);
            for (kind, tile) in [
                (BuildingKind::Granary, (10, 8)),
                (BuildingKind::Market, (11, 11)),
                (BuildingKind::Mine, (6, 9)),
                (BuildingKind::OilWell, (9, 13)),
            ] {
                world.spawn_building(owner, kind, tile);
            }
            let rates = ResourceKind::ALL.map(|kind| {
                world
                    .income_sources(owner, kind)
                    .map(|source| {
                        assert_eq!(world.buildings[&source.id].owner, owner);
                        source.rate.regular().expect("expected a steady producer")
                    })
                    .sum::<i32>()
            });
            for _ in 0..INCOME_SECONDS * u64::from(TICKS_PER_SECOND) {
                world.step(&[]);
            }
            let account = world.commerce_income(owner);
            for resource in ResourceKind::ALL {
                let index = resource as usize;
                assert!(rates[index] > 0);
                assert_eq!(
                    rates[index],
                    account[index].earned + account[index].withheld,
                    "{resource:?} / {nation:?}"
                );
            }
        }
    }

    #[test]
    fn vacant_jobs_remain_visible_and_farms_outside_a_district_are_separate() {
        let owner = FactionId(0);
        let mut world = World::new_skirmish(5, &["A", "B"]);
        let farm = world.spawn_building(owner, BuildingKind::Farm, (18, 18));
        let vacancy = world
            .income_sources(owner, ResourceKind::Food)
            .find(|s| s.id == farm)
            .unwrap();
        assert_eq!(vacancy.district, None);
        assert_eq!(vacancy.rate, SupplyRate::Regular(0));
        assert_eq!(world.worker_slots(farm).unwrap().available(), 1);
        assert!(
            !world
                .income_sources(FactionId(1), ResourceKind::Food)
                .any(|s| s.id == farm)
        );
    }
}
