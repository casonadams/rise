use super::{BuildChoice, MatchState};
use rise_core::sim::{Offer, TradeQuote, TrainingBlock, WorkerSlots};
use rise_core::{
    Age, BuildingKind, Exchange, Order, ResearchProject, ResourceKind, Resources, TechTrack,
    UnitKind, WonderKind,
};
use rise_render::art::Sprite;

pub(crate) fn shortfall(bank: Resources, cost: Resources) -> Option<String> {
    if bank.can_afford(cost) {
        return None;
    }
    let missing = ResourceKind::ALL
        .into_iter()
        .filter_map(|kind| {
            let amount = cost.amount(kind) - bank.amount(kind);
            (amount > 0).then(|| format!("{amount} {}", kind.label()))
        })
        .collect::<Vec<_>>()
        .join(", ");
    Some(format!("You still need {missing}."))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Catalog {
    waterways: bool,
    pub(crate) opening: rise_core::sim::Opening,
    pub(crate) explorer: Option<rise_core::EntityId>,
    pub(crate) rival_capital_known: bool,
    pub(crate) incoming_army: usize,
    pub(crate) incoming_citizens: usize,
    pub(crate) opening_city: Option<(rise_core::EntityId, Result<Offer, TrainingBlock>)>,
    pub(crate) construction: Vec<BuildingKind>,
    pub(crate) hill_mine_cost: Resources,
    pub(crate) costs: [Resources; BuildingKind::ALL.len()],
    pub(crate) wonders: super::wonders::Wonders,
    pub(crate) research: Vec<(ResearchProject, Offer)>,
    pub(crate) training: Vec<(UnitKind, Result<Offer, TrainingBlock>)>,
    pub(crate) trades: Vec<(Exchange, TradeQuote)>,
    sites: [usize; BuildingKind::ALL.len()],
    units: [usize; UnitKind::ALL.len()],
}

impl Catalog {
    pub(crate) fn supports(&self, kind: BuildingKind) -> bool {
        kind != BuildingKind::Wonder && (kind != BuildingKind::Harbor || self.waterways)
    }

    pub(crate) fn site_count(&self, kind: BuildingKind) -> usize {
        self.sites[kind as usize]
    }

    pub(crate) fn has(&self, kind: BuildingKind) -> bool {
        self.site_count(kind) > 0
    }

    pub(crate) fn has_unit(&self, kind: UnitKind) -> bool {
        self.units[kind as usize] > 0
    }

    pub(crate) fn price(&self, item: BuildChoice) -> Resources {
        match item {
            BuildChoice::Building(kind) => self.costs[kind as usize],
            BuildChoice::Wonder(kind) => kind.spec().cost,
        }
    }

    pub(crate) fn project(&self, project: ResearchProject) -> Option<Offer> {
        self.research
            .iter()
            .find(|(p, _)| *p == project)
            .map(|(_, q)| *q)
    }

    pub(crate) fn unit(&self, unit: UnitKind) -> Result<Offer, TrainingBlock> {
        self.training
            .iter()
            .find(|(kind, _)| *kind == unit)
            .map_or(Err(TrainingBlock::Producer), |(_, q)| *q)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Selection {
    pub(crate) orders: Vec<super::FieldOrder>,
    pub(crate) single_unit: Option<rise_core::EntityId>,
    pub(crate) members: Vec<(UnitKind, usize)>,
    pub(crate) icon: Option<Sprite>,
    pub(crate) health: Option<(i32, i32)>,
    pub(crate) producer: Option<super::Production>,
    pub(crate) flights: Option<super::aviation::FlightBoard>,
    pub(crate) slots: Option<(rise_core::EntityId, WorkerSlots)>,
    pub(crate) wonder: Option<WonderKind>,
    pub(crate) district: Option<rise_core::sim::DistrictEffect>,
    pub(crate) city: Option<(rise_core::EntityId, rise_core::sim::Development)>,
    pub(crate) task_hint: Option<String>,
    pub(crate) activity: &'static str,
    pub(crate) rank: Option<rise_core::sim::Service>,
    pub(crate) promoted: usize,
    pub(crate) nation: rise_core::Nation,
    pub(crate) army: usize,
    pub(crate) villagers: usize,
    pub(crate) idle_builders: usize,
    pub(crate) available_builders: usize,
    pub(crate) rivals: usize,
    pub(crate) grace: u32,
}

impl MatchState {
    fn opening_city(
        &self,
        age: Age,
    ) -> Option<(rise_core::EntityId, Result<Offer, TrainingBlock>)> {
        if age != Age::Ancient || !self.selected.is_empty() {
            return None;
        }
        let owner = self.local_faction;
        let city = self
            .world
            .buildings
            .values()
            .filter(|b| b.kind == BuildingKind::City && self.world.producer(owner, b.id).is_some())
            .min_by_key(|site| (site.queue.len(), site.id))?;
        Some((
            city.id,
            self.world.training_offer(owner, city.id, UnitKind::Citizen),
        ))
    }

    pub(super) fn catalog(&self, age: Age) -> Catalog {
        let world = &self.world;
        let owner = self.local_faction;
        let mut catalog = Catalog {
            waterways: world.settings().landscape.has_waterways(),
            opening: world.settings().opening,
            opening_city: self.opening_city(age),
            construction: world
                .construction_sites(owner)
                .map(|(kind, _, _)| kind)
                .collect(),
            hill_mine_cost: world.hill_mine_cost(owner),
            costs: BuildingKind::ALL.map(|kind| world.building_cost(owner, kind)),
            wonders: self.wonders(),
            ..Catalog::default()
        };
        for building in world
            .buildings
            .values()
            .filter(|b| b.owner == owner && b.hp > 0)
        {
            catalog.sites[building.kind as usize] += 1;
            for order in &building.queue {
                catalog.incoming_citizens += usize::from(order.kind == UnitKind::Citizen);
                catalog.incoming_army += usize::from(order.kind.is_land_combatant());
            }
        }
        for unit in world
            .units
            .values()
            .filter(|u| u.owner == owner && u.hp > 0)
        {
            catalog.units[unit.kind as usize] += 1;
        }
        catalog.explorer = world.idle_explorer(owner).map(|unit| unit.id);
        catalog.rival_capital_known = world
            .known_buildings(owner)
            .any(|b| b.capital && !world.allied(owner, b.owner));
        let projects = TechTrack::ALL
            .into_iter()
            .map(ResearchProject::Technology)
            .chain(age.next().map(ResearchProject::AdvanceTo));
        for project in projects {
            if let Some(offer) = world.research_offer(owner, project) {
                catalog.research.push((project, offer));
            }
        }
        if let Some(producer) = self.selected_building() {
            catalog.training = self.training_options(producer);
            if producer.kind == BuildingKind::Market {
                catalog.trades = self.trades();
            }
        }
        catalog
    }

    fn trades(&self) -> Vec<(Exchange, TradeQuote)> {
        ResourceKind::ALL
            .into_iter()
            .flat_map(|kind| [Exchange::Buy(kind), Exchange::Sell(kind)])
            .filter_map(|action| {
                Some((action, self.world.trade_quote(self.local_faction, action)?))
            })
            .collect()
    }

    pub(super) fn inspect_selection(&self) -> Selection {
        let owner = self.local_faction;
        let world = &self.world;
        let mut selection = Selection {
            nation: world.factions[&owner].nation,
            rivals: world
                .factions
                .values()
                .filter(|f| !world.allied(owner, f.id) && !f.defeated)
                .count(),
            grace: self.difficulty.opening_seconds(),
            ..Selection::default()
        };
        for u in world.units.values().filter(|u| u.owner == owner) {
            selection.army += usize::from(u.kind.is_land_combatant());
            selection.villagers += usize::from(u.kind == UnitKind::Citizen);
        }
        if let Some(b) = self.selected_building() {
            selection.icon = Some(self.site_icon(b));
            selection.health = Some((b.hp, b.kind.spec().max_hp));
            selection.producer = self.production();
            selection.slots = world.worker_slots(b.id).map(|slots| (b.id, slots));
            selection.wonder = b.wonder;
            selection.district = world.district_effect(b.id);
            selection.city = world.city_development(b.id).map(|d| (b.id, d));
            if b.kind == BuildingKind::Airfield {
                let board = self.flight_board(b.id);
                selection.task_hint = Some(board.description());
                selection.flights = Some(board);
            } else if b.kind == BuildingKind::Harbor {
                let available = world.available_shoals(owner);
                let rate = world.factions[&owner].fishing_rate();
                selection.task_hint = Some(format!(
                    "Free shoals  {available}   ·   +{rate} Food each per {}s   ·   Connect two Harbors for sea trade.",
                    rise_core::sim::INCOME_SECONDS
                ));
            }
        } else if let Some(u) = self.selected.first().and_then(|id| world.units.get(id)) {
            selection.orders = super::FieldOrder::ALL
                .into_iter()
                .filter(|&order| self.offers_order(order))
                .collect();
            selection.icon = Some(Sprite::actor(world, u));
            self.describe_group(&mut selection);
            if self.selected.len() == 1 {
                selection.single_unit = Some(u.id);
                selection.task_hint = self.unit_task_hint(u);
                selection.rank = u.kind.is_combatant().then_some(u.service);
            }
        }
        selection
    }

    fn unit_task_hint(&self, unit: &rise_core::sim::Unit) -> Option<String> {
        let world = &self.world;
        if world.embarked(unit) && !matches!(unit.order, Order::Trade(_)) {
            return Some("Aboard a ferry. Right-click land to disembark. Troops cannot fight until they reach shore.".into());
        }
        let window = rise_core::sim::INCOME_SECONDS;
        match unit.order {
            Order::Trade(_) => self
                .current_route(unit)
                .map(|status| format!("{status}. Wealth subject to cap. Shift+T to change route.")),
            Order::Fish(point) => {
                let food = world.factions[&unit.owner].fishing_rate();
                let label = if unit.pos == point {
                    "Fishing"
                } else {
                    "Heading to shoal"
                };
                Some(format!(
                    "{label}   ·   +{food} Food per {window}s while fishing. Move near a free shoal to switch."
                ))
            }
            Order::Construct => self.builder_hint(unit),
            Order::Attack(_)
            | Order::AttackMove { .. }
            | Order::DeployMerchant { .. }
            | Order::Duty(_)
            | Order::Garrison { .. }
            | Order::Gather(_)
            | Order::Idle
            | Order::MoveTo(_)
            | Order::Work(_) => world.road_for(unit).map(|_| {
                format!(
                    "Trade road   ·   +{}% movement on friendly, undisputed ground",
                    rise_core::sim::ROAD_SPEED_BONUS
                )
            }),
        }
    }

    fn describe_group(&self, selection: &mut Selection) {
        let mut counts = [0; UnitKind::ALL.len()];
        let mut health = (0, 0);
        let mut orders = None;
        for unit in self
            .selected
            .iter()
            .filter_map(|id| self.world.units.get(id))
            .filter(|u| u.owner == self.local_faction)
        {
            counts[unit.kind as usize] += 1;
            selection.promoted += usize::from(unit.service.rank() > rise_core::sim::Rank::Regular);
            selection.idle_builders += usize::from(unit.is_idle_citizen());
            selection.available_builders += usize::from(
                self.world
                    .builder_candidate(self.local_faction, unit.id)
                    .is_some(),
            );
            health.0 += unit.hp;
            health.1 += self.world.unit_spec(unit).max_hp;
            let duty = activity(&self.world, unit);
            orders = Some(if orders.is_none_or(|o| o == duty) {
                duty
            } else {
                "Mixed orders"
            });
        }
        selection.members = UnitKind::ALL
            .into_iter()
            .map(|kind| (kind, counts[kind as usize]))
            .filter(|(_, count)| *count > 0)
            .collect();
        selection.health = Some(health);
        selection.activity = orders.unwrap_or_default();
    }
}

pub(super) fn activity(world: &rise_core::World, unit: &rise_core::sim::Unit) -> &'static str {
    if world.surveying(unit).is_some() {
        return "Surveying";
    }
    if world.embarked(unit) {
        return "In transit by sea";
    }
    if let Some((labor, _)) = world.labor_at_site(unit) {
        return labor_label(labor);
    }
    order_label(world, unit)
}

fn order_label(world: &rise_core::World, unit: &rise_core::sim::Unit) -> &'static str {
    match &unit.order {
        Order::Idle => "Idle",
        Order::Duty(duty) => duty_label(*duty, world.recovery(unit)),
        Order::MoveTo(_) => "Moving",
        Order::Attack(_) => "Attacking",
        Order::AttackMove { .. } => "Advancing",
        Order::Work(_) | Order::Gather(_) => "Going to work",
        Order::Construct => "To building site",
        Order::Garrison { .. } => "Taking shelter",
        Order::DeployMerchant { .. } => "Deploying",
        Order::Trade(route) => trade_status(route.leg),
        Order::Fish(point) if *point != unit.pos => "Sailing to shoal",
        Order::Fish(_) => "Fishing",
    }
}

fn labor_label(job: rise_core::sim::Labor) -> &'static str {
    use rise_core::{ResourceKind, sim::Labor};
    match job {
        Labor::Harvest(ResourceKind::Food) => "Harvesting",
        Labor::Harvest(ResourceKind::Timber) => "Logging",
        Labor::Harvest(ResourceKind::Metal) => "Mining",
        Labor::Harvest(ResourceKind::Oil | ResourceKind::Wealth | ResourceKind::Knowledge) => {
            "Gathering"
        }
        Labor::Build => "Building",
        Labor::Repair => "Repairing",
    }
}

fn trade_status(leg: rise_core::types::TradeLeg) -> &'static str {
    if leg.established() {
        "Trading"
    } else {
        "Opening route"
    }
}

fn duty_label(duty: rise_core::Duty, recovery: Option<rise_core::sim::Recovery>) -> &'static str {
    use rise_core::{Duty, sim::Recovery};
    match duty {
        Duty::Holding => "Holding position",
        Duty::Patrolling { .. } => "Patrolling",
        Duty::Exploring(_) => "Exploring",
        Duty::Recovering(_) => match recovery {
            None | Some(Recovery::Returning) => "Falling back",
            Some(Recovery::Sheltering) => "Taking cover",
            Some(Recovery::Healing) => "Healing",
        },
        Duty::Repairing(_) => "To repair site",
        Duty::Escorting(_) => "Escorting",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_status_tracks_arrival_at_an_assigned_farm() {
        let mut game = MatchState::solo(31, "River", rise_core::Nation::Rome);
        let farm = game
            .world
            .buildings
            .values()
            .find(|b| b.owner == game.local_faction && b.kind == BuildingKind::Farm)
            .unwrap();
        let (farm_id, position) = (farm.id, farm.center());
        let id = game
            .world
            .units
            .values()
            .find(|u| u.order == Order::Work(farm_id))
            .unwrap()
            .id;
        game.selected = vec![id];
        game.world.units.get_mut(&id).unwrap().pos = rise_core::Vec2::ZERO;
        assert_eq!(game.hud().selection.activity, "Going to work");
        game.world.units.get_mut(&id).unwrap().pos = position;
        assert_eq!(game.hud().selection.activity, "Harvesting");
    }

    #[test]
    fn selection_counts_health_and_activity_across_the_whole_group() {
        let mut game = MatchState::solo(31, "River", rise_core::Nation::Rome);
        let units = game
            .world
            .units
            .values()
            .filter(|u| u.owner == game.local_faction);
        let expected = units
            .clone()
            .map(|u| game.world.unit_spec(u).max_hp)
            .sum::<i32>();
        game.selected = units.map(|u| u.id).collect();
        let first = game.selected[0];
        let member = game.world.units.get_mut(&first).unwrap();
        member.hp -= 3;
        member.order = Order::MoveTo(rise_core::Vec2::from_tile(12, 12));
        let group = game.hud().selection;
        assert_eq!(group.health, Some((expected - 3, expected)));
        assert_eq!(group.activity, "Mixed orders");
        assert_eq!(group.members.len(), 2);
        game.select_kind(UnitKind::Scout);
        let squad = game.hud();
        assert_eq!(squad.selected_count, 1);
        assert_eq!(squad.selection.members, [(UnitKind::Scout, 1)]);
    }
}
