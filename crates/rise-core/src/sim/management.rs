use super::World;
use crate::{
    Age, BuildingKind, EntityId, Exchange, FactionId, ManagementOrder, Order, ResourceKind,
    Resources, Staffing, Terrain, UnitKind,
};

const TRAINING_LIMIT: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer {
    pub cost: Resources,
    pub ticks: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrainingBlock {
    Producer,
    QueueFull,
    TradeRoute,
    FishingGround,
    Population,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkerSlots {
    pub capacity: usize,
    pub assigned: usize,
}

impl WorkerSlots {
    pub const fn available(self) -> usize {
        self.capacity.saturating_sub(self.assigned)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradeQuote {
    pub price: Resources,
    pub receives: Resources,
}

impl super::Unit {
    pub fn is_idle_citizen(&self) -> bool {
        self.hp > 0 && self.kind == UnitKind::Citizen && self.order == Order::Idle
    }
}

impl World {
    pub fn idle_citizens(&self, owner: FactionId) -> impl Iterator<Item = &super::Unit> {
        self.units
            .values()
            .filter(move |u| u.owner == owner && u.is_idle_citizen())
    }

    pub(super) fn manage(
        &mut self,
        owner: FactionId,
        order: &ManagementOrder,
        report: &mut super::TickReport,
    ) {
        match order {
            ManagementOrder::Assign { units, maneuver } => {
                self.assign_maneuver(owner, units, *maneuver)
            }
            ManagementOrder::March { units, plan } => self.march(owner, units, *plan),
            ManagementOrder::Team(order) => self.team_order(owner, *order),
            ManagementOrder::Envoy(order) => self.send_envoy(owner, *order, report),
            ManagementOrder::Dispatch(plan) => self.dispatch_flight(owner, *plan),
            ManagementOrder::Council(order) => self.council_order(owner, *order),
            ManagementOrder::CancelResearch(project) => self.cancel_research(owner, *project),
            ManagementOrder::Production { building, order } => {
                self.production_order(owner, *building, *order)
            }
            ManagementOrder::CancelTraining(id) => self.cancel_training(owner, *id),
            ManagementOrder::Trade(action) => self.exchange(owner, *action),
            ManagementOrder::Route(order) => self.assign_route(owner, *order),
            ManagementOrder::Aid {
                recipient,
                resource,
            } => self.send_aid(owner, *recipient, *resource, report),
            ManagementOrder::Stop(units) => self.stop_units(owner, units),
            ManagementOrder::Staff(request) => self.set_staffing(owner, *request),
        }
    }

    fn set_staffing(&mut self, owner: FactionId, request: Staffing) {
        match request {
            Staffing::Fill(site) => self.fill_vacancy(owner, site),
            Staffing::Release(site) => self.release_worker(owner, site),
            Staffing::Assist { citizen, tile } => self.assist_construction(owner, citizen, tile),
            Staffing::NewSite {
                citizen,
                kind,
                tile,
            } => {
                self.staff_new_site(owner, citizen, kind, tile);
            }
        }
    }

    fn stop_units(&mut self, owner: FactionId, units: &[EntityId]) {
        for &id in units {
            if self.units.get(&id).is_some_and(|unit| unit.owner == owner) {
                self.issue_order(id, Order::Idle, None);
            }
        }
    }

    pub fn training_offer(
        &self,
        owner: FactionId,
        building: EntityId,
        kind: UnitKind,
    ) -> Result<Offer, TrainingBlock> {
        let f = self.factions.get(&owner).ok_or(TrainingBlock::Producer)?;
        let b = self
            .producer(owner, building)
            .filter(|b| b.kind.can_train(kind))
            .ok_or(TrainingBlock::Producer)?;
        if b.kind != BuildingKind::Market && !b.kind.unlocked(f.age, f.tech) {
            return Err(TrainingBlock::Producer);
        }
        if b.queue.len() >= TRAINING_LIMIT {
            return Err(TrainingBlock::QueueFull);
        }
        if kind == UnitKind::FishingBoat && self.available_shoals(owner) == 0 {
            return Err(TrainingBlock::FishingGround);
        }
        if kind.trade_terminal().is_some() && !self.can_train_route(owner, kind) {
            return Err(TrainingBlock::TradeRoute);
        }
        let spec = kind.spec_in(f.age);
        if self.population_used(owner) + spec.pop_cost > self.population_cap(owner) {
            return Err(TrainingBlock::Population);
        }
        let mut cost = spec.cost;
        if kind == UnitKind::Merchant {
            let extra = 10 * self.unit_commitments(owner, kind) as i32;
            cost.timber += extra;
            cost.wealth += extra;
        }
        let train_pct = if f.council.has(super::Law::RoyalGuard) {
            if b.kind == BuildingKind::Barracks {
                cost = cost.scaled_percent(100 - super::Law::RECRUIT_DISCOUNT);
            }
            100 - super::Law::TRAINING_REDUCTION
        } else {
            100
        };
        let ticks = (i32::from(spec.train_ticks) * f.nation.spec().train_time_pct * train_pct
            / 10_000)
            .max(10) as u32;
        Ok(Offer { cost, ticks })
    }

    fn cancel_training(&mut self, owner: FactionId, id: EntityId) {
        if let Some(b) = self.buildings.get_mut(&id).filter(|b| b.owner == owner)
            && let Some(f) = self.factions.get_mut(&owner)
            && let Some(last) = b.queue.pop_back()
        {
            if b.queue.is_empty() {
                b.repeat = None;
            }
            f.resources.refund(last.price);
        }
    }

    pub fn workplace_capacity(&self, kind: BuildingKind, (x, y): (i32, i32)) -> Option<usize> {
        if !self.map.in_bounds(x, y) {
            return None;
        }
        match kind.worker_resource()? {
            ResourceKind::Food => Some(1),
            ResourceKind::Timber => Some(
                (y - 1..=y + 1)
                    .flat_map(|ty| (x - 1..=x + 1).map(move |tx| (tx, ty)))
                    .filter(|&(tx, ty)| self.map.terrain_at(tx, ty) == Terrain::Forest)
                    .count(),
            ),
            ResourceKind::Metal
            | ResourceKind::Wealth
            | ResourceKind::Knowledge
            | ResourceKind::Oil => None,
        }
    }

    pub fn worker_slots(&self, site: EntityId) -> Option<WorkerSlots> {
        let b = self.buildings.get(&site)?;
        let capacity = self.workplace_capacity(b.kind, b.tile)?;
        let assigned = self
            .units
            .values()
            .filter(|unit| unit.owner == b.owner && unit.order == Order::Work(site))
            .count();
        Some(WorkerSlots { capacity, assigned })
    }

    fn fill_vacancy(&mut self, owner: FactionId, site: EntityId) {
        let Some(building) = self
            .buildings
            .get(&site)
            .filter(|b| b.owner == owner && b.hp > 0)
        else {
            return;
        };
        let worker = self
            .idle_citizens(owner)
            .min_by_key(|u| (u.pos.distance_sq(building.center()), u.id));
        if let Some(worker) = worker {
            self.order_work(owner, &[worker.id], site);
        }
    }

    fn release_worker(&mut self, owner: FactionId, site: EntityId) {
        let Some(building) = self.buildings.get(&site).filter(|b| b.owner == owner) else {
            return;
        };
        if let Some(worker) = self
            .units
            .values()
            .filter(|u| u.owner == owner && u.order == Order::Work(site))
            .max_by_key(|u| (u.pos.distance_sq(building.center()), u.id))
        {
            self.issue_order(worker.id, Order::Idle, None);
        }
    }

    fn staff_new_site(
        &mut self,
        owner: FactionId,
        citizen: EntityId,
        kind: BuildingKind,
        tile: (i32, i32),
    ) {
        if self.workplace_capacity(kind, tile).is_none_or(|c| c == 0) {
            return;
        }
        if self.units.get(&citizen).is_none_or(|u| {
            u.kind != UnitKind::Citizen
                || u.owner != owner
                || u.hp <= 0
                || u.order == Order::Construct
        }) {
            return;
        }
        if let Some(building) = self.try_build(owner, kind, tile) {
            self.order_work(owner, &[citizen], building);
        }
    }

    pub fn trade_quote(&self, owner: FactionId, action: Exchange) -> Option<TradeQuote> {
        let f = self.factions.get(&owner)?;
        let has_market = self.buildings.values().any(|b| {
            b.owner == owner
                && b.kind == BuildingKind::Market
                && b.hp > 0
                && b.economic_city
                    .is_some_and(|city| self.cities(owner).any(|c| c.id == city))
        });
        if !has_market {
            return None;
        }
        let (Exchange::Buy(kind) | Exchange::Sell(kind)) = action;
        let premium = match kind {
            ResourceKind::Food | ResourceKind::Timber | ResourceKind::Metal => 0,
            ResourceKind::Oil if f.age >= Age::Industrial => 20,
            ResourceKind::Oil | ResourceKind::Wealth | ResourceKind::Knowledge => return None,
        };
        let mut goods = Resources::default();
        goods.add_kind(kind, 50);
        let spread = f.nation.market_fee(15 - i32::from(f.tech.commerce));
        let wealth = |change| Resources {
            wealth: 50 + premium + change,
            ..Resources::default()
        };
        Some(match action {
            Exchange::Buy(_) => TradeQuote {
                price: wealth(spread),
                receives: goods,
            },
            Exchange::Sell(_) => TradeQuote {
                price: goods,
                receives: wealth(-spread),
            },
        })
    }

    fn exchange(&mut self, owner: FactionId, action: Exchange) {
        if let Some(deal) = self.trade_quote(owner, action)
            && let Some(f) = self.factions.get_mut(&owner)
            && f.resources.spend(deal.price)
        {
            f.resources.refund(deal.receives);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Command, Nation, ResearchProject, TechTrack};

    fn fixture() -> World {
        let mut w = World::new_skirmish_with_nations(
            32,
            &[("Athens", Nation::Greece), ("Rome", Nation::Rome)],
        );
        let f = w.factions.get_mut(&HOME).unwrap();
        f.resources = Resources::new(500, 500, 500, 500, 500, 0);
        f.tech.commerce = 1;
        w
    }

    #[test]
    fn research_and_training_refund_the_amount_paid_once_to_the_owner() {
        let mut w = fixture();
        let initial = w.factions[&HOME].resources;
        let city = w.capitals[&HOME];
        let project = ResearchProject::Technology(TechTrack::Civic);
        let research = w.research_offer(HOME, project).unwrap();
        let training = w.training_offer(HOME, city, UnitKind::Citizen).unwrap();
        assert!(research.cost.food < TechTrack::Civic.base_cost(1).food);
        let mut after = initial;
        assert!(after.spend(research.cost) && after.spend(training.cost));
        w.step(&[
            (HOME, Command::research(TechTrack::Civic)),
            (
                HOME,
                Command::Train {
                    building: city,
                    kind: UnitKind::Citizen,
                },
            ),
        ]);
        assert_eq!(w.factions[&HOME].resources, after);
        assert_eq!(
            w.buildings[&city].queue[0].ticks_left as u32,
            training.ticks - 1
        );
        assert_eq!(
            w.research_jobs(HOME).next(),
            Some((project, Some(research.ticks - 1)))
        );
        w.factions.get_mut(&HOME).unwrap().tech.science = 3;
        let cancel = |owner| {
            [
                (
                    owner,
                    Command::Manage(ManagementOrder::CancelResearch(project)),
                ),
                (
                    owner,
                    Command::Manage(ManagementOrder::CancelTraining(city)),
                ),
            ]
        };
        w.step(&cancel(FactionId(1)));
        assert_eq!(w.factions[&HOME].resources, after);
        w.step(&cancel(HOME));
        assert_eq!(w.factions[&HOME].resources, initial);
        assert!(w.buildings[&city].queue.is_empty() && w.research_jobs(HOME).next().is_none());
        w.step(&cancel(HOME));
        assert_eq!(w.factions[&HOME].resources, initial);
        assert_eq!(w.commerce_income(HOME)[0].earned, 0);
    }

    #[test]
    fn persian_market_fees_are_halved_and_a_round_trip_still_costs_wealth() {
        let mut w = fixture();
        w.spawn_building(HOME, BuildingKind::Market, (11, 8));
        let good = ResourceKind::Timber;
        for (nation, commerce, buy, sell) in [
            (Nation::Greece, 1, 64, 36),
            (Nation::Persia, 1, 57, 43),
            (Nation::Persia, crate::MAX_TECH_LEVEL, 54, 46),
        ] {
            let side = w.factions.get_mut(&HOME).unwrap();
            side.nation = nation;
            side.tech.commerce = commerce;
            let purchase = w.trade_quote(HOME, Exchange::Buy(good)).unwrap();
            let sale = w.trade_quote(HOME, Exchange::Sell(good)).unwrap();
            assert_eq!(purchase.receives, sale.price);
            assert_eq!(purchase.price.wealth, buy);
            assert_eq!(sale.receives.wealth, sell);
            assert!(purchase.price.wealth > sale.receives.wealth);
        }
    }

    #[test]
    fn exchanging_requires_a_working_market_and_cannot_mint_resources() {
        let mut w = fixture();
        let f = w.factions.get_mut(&HOME).unwrap();
        f.resources.timber = 0;
        let action = Exchange::Buy(ResourceKind::Timber);
        let buy = Command::Manage(ManagementOrder::Trade(action));
        let initial = w.factions[&HOME].resources;
        w.step(&[(HOME, buy.clone())]);
        assert_eq!(w.factions[&HOME].resources, initial);
        let market = w.spawn_building(HOME, BuildingKind::Market, (11, 8));
        let quote = w.trade_quote(HOME, action).unwrap();
        for kind in [
            ResourceKind::Knowledge,
            ResourceKind::Wealth,
            ResourceKind::Oil,
        ] {
            assert!(w.trade_quote(HOME, Exchange::Buy(kind)).is_none());
        }
        w.step(&[(HOME, buy.clone())]);
        let paid = w.factions[&HOME].resources;
        assert_eq!(paid.wealth, initial.wealth - quote.price.wealth);
        assert_eq!(paid.timber, quote.receives.timber);
        assert_eq!(
            w.commerce_income(HOME)[ResourceKind::Timber as usize].earned,
            0
        );
        w.step(&[(
            HOME,
            Command::Manage(ManagementOrder::Trade(Exchange::Sell(ResourceKind::Timber))),
        )]);
        assert!(w.factions[&HOME].resources.wealth < initial.wealth);
        assert_eq!(w.factions[&HOME].resources.timber, 0);
        w.factions.get_mut(&HOME).unwrap().resources.wealth = 0;
        w.step(&[(HOME, buy)]);
        assert_eq!(w.factions[&HOME].resources.timber, 0);
        w.buildings.remove(&market);
        assert_eq!(w.trade_quote(HOME, action), None);
    }

    #[test]
    fn vacancies_prefer_idle_neighbors_and_reserve_only_one_job() {
        let mut w = fixture();
        let farm = w.spawn_building(HOME, BuildingKind::Farm, (16, 8));
        let far = w.spawn_unit(HOME, UnitKind::Citizen, crate::Vec2::from_tile(12, 8));
        let near = w.spawn_unit(HOME, UnitKind::Citizen, crate::Vec2::from_tile(15, 8));
        let tied = w.spawn_unit(HOME, UnitKind::Citizen, crate::Vec2::from_tile(15, 8));
        let staff = Command::Manage(ManagementOrder::Staff(Staffing::Fill(farm)));
        let release = Command::Manage(ManagementOrder::Staff(Staffing::Release(farm)));
        let rival = FactionId(1);
        w.step(&[
            (rival, staff.clone()),
            (HOME, staff.clone()),
            (HOME, staff),
            (rival, release.clone()),
        ]);
        assert_eq!(w.units[&near].order, Order::Work(farm));
        assert_eq!(w.units[&tied].order, Order::Idle);
        assert_eq!(w.units[&far].order, Order::Idle);
        assert_eq!(w.worker_slots(farm).unwrap().assigned, 1);
        w.step(&[(HOME, release)]);
        assert_eq!(w.units[&near].order, Order::Idle);
        assert_eq!(w.worker_slots(farm).unwrap().assigned, 0);
    }

    #[test]
    fn workers_fill_new_farms_and_only_their_owner_can_stop_them() {
        let mut w = fixture();
        let citizen = w
            .units
            .values()
            .find(|u| u.owner == HOME && u.kind == UnitKind::Citizen)
            .unwrap()
            .id;
        let build = Command::Manage(ManagementOrder::Staff(Staffing::NewSite {
            citizen,
            kind: BuildingKind::Farm,
            tile: (11, 8),
        }));
        let count = w.buildings.len();
        w.step(&[(FactionId(1), build.clone())]);
        assert_eq!(w.buildings.len(), count);
        w.step(&[(HOME, build)]);
        let farm = w.buildings.values().find(|b| b.tile == (11, 8)).unwrap();
        assert_eq!(w.units[&citizen].order, Order::Work(farm.id));
        assert_eq!(w.worker_slots(farm.id).unwrap().available(), 0);
        let id = farm.id;
        let stop = Command::Manage(ManagementOrder::Stop(vec![citizen]));
        w.step(&[(FactionId(1), stop.clone())]);
        assert_eq!(w.units[&citizen].order, Order::Work(id));
        w.step(&[(HOME, stop)]);
        assert_eq!(w.units[&citizen].order, Order::Idle);
        assert_eq!(w.worker_slots(id).unwrap().available(), 1);
    }

    const HOME: FactionId = FactionId(0);

    #[test]
    fn an_unnamed_wonder_cannot_bypass_construction_requirements() {
        let mut w = World::new_skirmish(32, &["Rome", "Persia"]);
        let amount = Resources::new(999, 999, 999, 999, 999, 999);
        w.factions.get_mut(&HOME).unwrap().resources = amount;
        let kind = BuildingKind::Wonder;
        let tile = (11, 8);
        assert!(w.can_place_building(HOME, kind, tile));
        w.step(&[(HOME, Command::Build { kind, tile })]);
        assert!(w.buildings.values().all(|b| b.kind != kind));
        assert_eq!(w.factions[&HOME].resources, amount);
    }
}

#[cfg(test)]
mod forest_tests {
    use super::*;
    use crate::Command;

    #[test]
    fn camps_without_a_single_timber_job_are_rejected_by_preview_and_simulation() {
        let mut world = World::new_skirmish(71, &["A", "B"]);
        let owner = FactionId(0);
        let wood = BuildingKind::Woodcutter;
        let site = (8, 10);
        let stores = world.factions[&owner].resources;
        assert_eq!(world.workplace_capacity(wood, site), Some(0));
        assert!(!world.can_place_building(owner, wood, site));
        world.step(&[(
            owner,
            Command::Build {
                kind: wood,
                tile: site,
            },
        )]);
        assert_eq!(world.factions[&owner].resources, stores);
    }
}
