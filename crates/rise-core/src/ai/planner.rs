use super::Difficulty;
use super::strategy::{self, Goal};
use crate::{
    Age, BuildingKind, Command, Exchange, Faction, ManagementOrder, ResearchOrder, ResearchProject,
    ResourceKind, Resources, UnitKind, World, sim::AllegianceStatus,
};

pub(super) struct Planner<'a> {
    pub(super) world: &'a World,
    pub(super) shelter: &'a super::shelter::Plan,
    pub(super) faction: &'a Faction,
    sites: [usize; BuildingKind::ALL.len()],
    units: [usize; UnitKind::ALL.len()],
    combatants: usize,
}

pub(super) struct Purchase {
    pub(super) order: Command,
    pub(super) cost: Resources,
}

impl<'a> Planner<'a> {
    pub(super) fn new(
        world: &'a World,
        faction: &'a Faction,
        shelter: &'a super::shelter::Plan,
    ) -> Self {
        let owner = faction.id;
        let mut sites = [0; BuildingKind::ALL.len()];
        let mut units = [0; UnitKind::ALL.len()];
        for building in world
            .buildings
            .values()
            .filter(|b| b.owner == owner && b.hp > 0)
        {
            sites[building.kind as usize] += 1;
        }
        for (kind, _, _) in world.construction_sites(owner) {
            sites[kind as usize] += 1;
        }
        for kind in world.committed_unit_kinds(owner) {
            units[kind as usize] += 1;
        }
        let combatants = UnitKind::ALL
            .into_iter()
            .filter(|u| u.is_land_combatant())
            .map(|u| units[u as usize])
            .sum();
        Self {
            world,
            faction,
            shelter,
            sites,
            units,
            combatants,
        }
    }

    pub(super) fn purchase(
        &self,
        difficulty: Difficulty,
        search: super::survey::Search,
    ) -> Option<Command> {
        let f = self.faction;
        if search != super::survey::Search::Routine
            && let Some(scout) = self.consider(Goal::Train(UnitKind::Scout, 1))
            && f.resources.can_afford(scout.cost)
        {
            return Some(scout.order);
        }
        if let Some(backup) = self.protect_science() {
            return Some(backup);
        }
        let rule = self.world.settings().victory;
        let priorities = strategy::plan(self.world, f, difficulty);
        let recovery = (f.age == Age::Information && !strategy::contested(rule)).then_some(
            Goal::Build(BuildingKind::Library, crate::sim::SCIENCE_LIBRARIES),
        );
        let purchase = recovery
            .into_iter()
            .chain(priorities)
            .find_map(|goal| self.consider(goal))?;
        self.pay(purchase)
    }

    fn protect_science(&self) -> Option<Command> {
        use crate::sim::{SCIENCE_LIBRARIES, Victory};
        let owner = self.faction.id;
        if self.sites[BuildingKind::Library as usize] != SCIENCE_LIBRARIES
            || !self
                .world
                .victory_bids()
                .any(|(id, bid)| id == owner && bid.kind == Victory::Science)
        {
            return None;
        }
        let exposed = self.world.buildings.values().any(|site| {
            site.owner == owner
                && site.kind == BuildingKind::Library
                && self.shelter.threats.exposed(site.center())
        });
        if !exposed {
            return None;
        }
        let spare = self.build(BuildingKind::Library)?;
        self.faction
            .resources
            .can_afford(spare.cost)
            .then_some(spare.order)
    }

    pub(super) fn mobilize(&self) -> Option<Command> {
        let purchase = self
            .recruit(UnitKind::Hoplite)
            .or_else(|| self.consider(Goal::Build(BuildingKind::Barracks, 1)))?;
        self.pay(purchase)
    }

    fn plan_site(&self, kind: BuildingKind, count: usize) -> Option<Purchase> {
        let f = self.faction;
        if self.sites[kind as usize] >= count || !kind.unlocked(f.age, f.tech) {
            return None;
        }
        if kind == BuildingKind::Airfield
            && f.resources.oil < crate::sim::AirService::Survey.price().oil
        {
            return None;
        }
        if kind == BuildingKind::City && self.world.city_limit(f.id) < count {
            return None;
        }
        self.build(kind)
    }

    fn consider(&self, goal: Goal) -> Option<Purchase> {
        let f = self.faction;
        match goal {
            Goal::Build(kind, count) => self.plan_site(kind, count),
            Goal::Train(kind, count) => {
                if self.units[kind as usize] >= count {
                    return None;
                }
                self.recruit(kind)
            }
            Goal::Army(size) => self.army(size),
            Goal::Advance(age) => self.advance(age),
            Goal::Research(track, level) => {
                if f.tech.level(track) >= level {
                    return None;
                }
                self.research(ResearchProject::Technology(track), Command::research(track))
            }
            Goal::Legislate(seat) => self.propose(seat),
            Goal::Allegiance => self.allegiance(),
            Goal::Wonder => self.monument(),
            Goal::Patronage => self.patronage(),
        }
    }

    fn army(&self, size: usize) -> Option<Purchase> {
        if self.combatants >= size {
            return None;
        }
        let kind = match self.combatants % 6 {
            1 | 4 => UnitKind::Slinger,
            3 => UnitKind::Cavalry,
            5 => UnitKind::Siege,
            _ => UnitKind::Hoplite,
        };
        self.recruit(kind)
            .or_else(|| self.recruit(UnitKind::Hoplite))
    }

    fn recruit(&self, kind: UnitKind) -> Option<Purchase> {
        let owner = self.faction.id;
        let producer = self.world.buildings.values().find(|b| {
            b.owner == owner
                && b.kind.can_train(kind)
                && b.queue.is_empty()
                && self.world.producer(owner, b.id).is_some()
                && (kind != UnitKind::Citizen || !self.shelter.threats.exposed(b.center()))
        })?;
        let offer = self.world.training_offer(owner, producer.id, kind).ok()?;
        Some(Purchase {
            order: Command::Train {
                building: producer.id,
                kind,
            },
            cost: offer.cost,
        })
    }

    fn advance(&self, age: Age) -> Option<Purchase> {
        let f = self.faction;
        if f.age.next() != Some(age)
            || (age == Age::Classical && f.tech.classical_techs_missing() > 0)
        {
            return None;
        }
        self.research(ResearchProject::AdvanceTo(age), Command::AdvanceAge)
    }

    fn research(&self, project: ResearchProject, order: Command) -> Option<Purchase> {
        let owner = self.faction.id;
        if self.sites[BuildingKind::Library as usize] == 0
            || self.world.research_jobs(owner).any(|(p, _)| p == project)
        {
            return None;
        }
        let cost = self.world.research_offer(owner, project)?.cost;
        Some(Purchase { order, cost })
    }

    fn propose(&self, seat: crate::sim::Seat) -> Option<Purchase> {
        let f = self.faction;
        if f.council.active(seat).is_some() {
            return None;
        }
        let law = strategy::policy(seat, f.nation, self.world.settings().victory);
        let terms = self.world.council_offer(f.id, law).ok()?;
        f.resources.can_afford(terms.cost).then_some(Purchase {
            order: Command::Manage(ManagementOrder::Council(crate::sim::CouncilOrder::Propose(
                law,
            ))),
            cost: terms.cost,
        })
    }

    fn allegiance(&self) -> Option<Purchase> {
        let owner = self.faction.id;
        if self.world.allegiance(owner) != AllegianceStatus::Available {
            return None;
        }
        let tower = self
            .world
            .buildings
            .values()
            .find(|b| b.owner == owner && b.kind == BuildingKind::Watchtower)?;
        Some(Purchase {
            order: Command::Research(ResearchOrder::Allegiance { tower: tower.id }),
            cost: self.world.allegiance_cost(owner),
        })
    }

    fn pay(&self, proposal: Purchase) -> Option<Command> {
        let bank = self.faction.resources;
        if bank.can_afford(proposal.cost) {
            return Some(proposal.order);
        }
        if bank.metal < proposal.cost.metal
            && let Some(mine) = self.consider(Goal::Build(BuildingKind::Mine, 1))
            && bank.can_afford(mine.cost)
        {
            return Some(mine.order);
        }
        if self.sites[BuildingKind::Market as usize] == 0 {
            return None;
        }
        let trade = self.exchange_for(proposal.cost)?;
        Some(Command::Manage(ManagementOrder::Trade(trade)))
    }

    fn exchange_for(&self, cost: Resources) -> Option<Exchange> {
        let bank = self.faction.resources;
        let goods = [
            ResourceKind::Food,
            ResourceKind::Timber,
            ResourceKind::Metal,
            ResourceKind::Oil,
        ];
        let quote = |action| self.world.trade_quote(self.faction.id, action);
        let surplus = |kind: ResourceKind| bank.amount(kind) - cost.amount(kind);
        let shortage = goods.into_iter().find(|&kind| surplus(kind) < 0);
        if let Some(kind) = shortage {
            let order = Exchange::Buy(kind);
            if bank.wealth - cost.wealth >= quote(order)?.price.wealth {
                return Some(order);
            }
        } else if bank.wealth >= cost.wealth {
            return None;
        }
        let sale = goods.into_iter().max_by_key(|&kind| surplus(kind))?;
        let order = Exchange::Sell(sale);
        let reserve = 3 * quote(order)?.price.amount(sale);
        (surplus(sale) >= reserve).then_some(order)
    }
}
