mod campaign;
pub use campaign::{BRIDGE_GUARDS, ExpeditionGoal, MissionZone};
pub use campaign::{CAMPAIGN_PLAYER, Chapter, Objective, Progress, Scenario};
mod capture;
mod cities;
pub use cities::CityName;
mod combat;
pub use combat::{AttackPreview, Combatant, HitPower, Impact, Strike, Subject};
mod events;
pub use events::{Event, TickReport};
mod commerce;
mod council;
pub use council::{Bill, Council, CouncilBlock, CouncilOrder, Law, Seat};
mod defense;
mod diplomacy;
pub use diplomacy::{
    ANSWER_SECONDS, Accord, EnvoyBlock, EnvoyOrder, Negotiation, PACT_NOTICE, PACT_SECONDS,
    PactEvent, PactPhase, Proposal, Response,
};
mod districts;
mod economy;
pub use economy::{IncomeSource, SupplyRate};
mod expansion;
mod flight;
pub use flight::{
    AIRLIFT_CAPACITY, AirService, BOARDING_RADIUS, Flight, FlightBlock, FlightEvent, FlightOffer,
    FlightPhase, FlightPlan, FlightRoute, RELIEF_HEAL, SURVEY_RADIUS,
};
mod formation;
pub use formation::{Formation, March, MarchMode, Queueing, Station, WAYPOINT_LIMIT};
mod frontier;
mod garrison;
mod growth;
pub use growth::{CityTier, Development};
mod landmarks;
pub use landmarks::{Landmark, LandmarkKind, LandmarkStatus};
mod labor;
pub use labor::Labor;
mod management;
mod maritime;
mod merchant;
mod monuments;
pub use monuments::{WonderBenefits, WonderBlock, WonderEvent, WonderForecast, WonderProject};
mod reconnaissance;
pub use management::{Offer, TradeQuote, TrainingBlock, WorkerSlots};
mod movement;
mod navigation;
mod placement;
mod production;
pub use placement::PlacementBlock;
pub use production::RallyJob;
mod requests;
pub use requests::{
    REQUEST_INTERVAL, REQUEST_SECONDS, RequestId, RequestKind, TeamOrder, TeamRequest,
};
mod research;
mod service;
pub use service::{RECOVERY_DELAY, RECOVERY_PER_SECOND, Rank, Recovery, Service};
mod skirmish;
pub use skirmish::{Landscape, Opening, Skirmish};
mod teams;
pub use teams::{AID_GOODS, AID_SIZE, Teams};
mod tactics;
pub use tactics::REPAIR_PER_TIMBER;
mod trade;
pub use trade::{ROAD_SPEED_BONUS, RoadLink, RouteBlock, RouteOffer, RouteOrder, TradeRoad};
mod upgrades;
mod victory;
pub use victory::{
    AGE_SCORE, CITY_SCORE, CONTROL_CITIES, FreePlayProgress, LAND_SCORE, PRESTIGE_SECONDS,
    RESEARCH_SCORE, SCIENCE_LIBRARIES, TERRITORY_THRESHOLD, VICTORY_HOLD_SECONDS, Victory,
    VictoryBid, VictoryRule, WONDER_SCORE,
};
#[cfg(test)]
mod watchtower_tests;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::fixed::{FIXED_SCALE, Vec2};
use crate::map::{Map, ResourceNode, Terrain};
use crate::nation::Nation;
use crate::rare::RareSite;
use crate::rng::Rng;
use crate::tech::TechLevels;
use crate::types::{
    Age, BuildingKind, Command, EntityId, FactionId, MerchantDeployment, Order, ResourceKind,
    Resources, TICKS_PER_SECOND, Tick, UnitKind,
};
use crate::vision::{Visibility, VisionGrid};
use crate::wonder::WonderKind;

pub(crate) use self::capture::in_capture_range;
pub use self::capture::{CAPTURE_RADIUS, CapitalSiege, CaptureReport, CityStatus};
pub use self::commerce::IncomeReading;
use self::commerce::{IncomeLedger, credit_income};
#[cfg(test)]
use self::defense::ATTRITION_INTERVAL;
pub use self::defense::{AttritionField, AttritionState, SUPPLY_RANGE};
pub use self::districts::{DistrictEffect, DistrictOutput, DistrictSite, Improvement};
use self::expansion::ConstructionSite;
pub use self::expansion::{BuildingWork, CITY_ECONOMIC_RADIUS, CREW_LIMIT};
pub use self::frontier::{FRONTIER_REACH, FrontierSurvey};
pub use self::garrison::GarrisonStatus;
use self::research::ResearchJob;
pub use self::research::{AllegianceStatus, ResearchProject};

const GATHER_RANGE: i32 = FIXED_SCALE * 2;
const AGGRO_RANGE: i32 = FIXED_SCALE * 5;
const GATHER_AMOUNT: i32 = 8;
const ECONOMY_INTERVAL: u64 = TICKS_PER_SECOND as u64;
pub const INCOME_SECONDS: u64 = 30;
const OPENING_INCOME_RATE: i32 = 10;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Faction {
    pub id: FactionId,
    pub name: String,
    pub nation: Nation,
    pub age: Age,
    pub resources: Resources,
    pub tech: TechLevels,
    pub council: Council,
    pub defeated: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub id: EntityId,
    pub owner: FactionId,
    pub kind: UnitKind,
    pub pos: Vec2,
    pub hp: i32,
    pub cooldown: u16,
    pub service: Service,
    pub order: Order,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TrainOrder {
    pub kind: UnitKind,
    pub ticks_left: u16,
    pub price: Resources,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Building {
    pub id: EntityId,
    pub owner: FactionId,
    pub kind: BuildingKind,
    pub wonder: Option<WonderKind>,
    pub city_name: Option<CityName>,
    pub tile: (i32, i32),
    pub hp: i32,
    pub queue: VecDeque<TrainOrder>,
    economic_city: Option<EntityId>,
    defense_cooldown: u16,
    pub rally_point: Option<Vec2>,
    repeat: Option<UnitKind>,
}

impl Building {
    pub fn district_center(&self) -> Option<EntityId> {
        if self.kind == BuildingKind::City {
            Some(self.id)
        } else {
            self.economic_city
        }
    }

    pub const fn center(&self) -> Vec2 {
        Vec2::from_tile(self.tile.0, self.tile.1)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct World {
    pub tick: Tick,
    pub seed: u64,
    settings: Skirmish,
    campaign: Option<campaign::Run>,
    pub map: Map,
    pub factions: BTreeMap<FactionId, Faction>,
    pub units: BTreeMap<EntityId, Unit>,
    pub buildings: BTreeMap<EntityId, Building>,
    pub nodes: BTreeMap<EntityId, ResourceNode>,
    pub vision: BTreeMap<FactionId, VisionGrid>,
    pub winner: Option<FactionId>,
    victory: victory::VictoryState,
    next_id: u32,
    research: BTreeMap<EntityId, VecDeque<ResearchJob>>,
    allegiance_complete: BTreeSet<FactionId>,
    construction: Vec<ConstructionSite>,
    commissions: BTreeMap<FactionId, monuments::Commission>,
    flights: BTreeMap<EntityId, Flight>,
    envoys: diplomacy::Envoys,
    requests: BTreeMap<FactionId, TeamRequest>,
    courses: BTreeMap<EntityId, navigation::Course>,
    marches: BTreeMap<EntityId, formation::MarchQueue>,
    trade_arrivals: trade::TradeHistory,
    rare_sites: BTreeMap<EntityId, RareSite>,
    heritage: landmarks::Heritage,
    city_statuses: BTreeMap<EntityId, CityStatus>,
    capitals: BTreeMap<FactionId, EntityId>,
    sieges: BTreeMap<EntityId, CapitalSiege>,
    garrisons: BTreeMap<EntityId, BTreeMap<EntityId, Unit>>,
    #[serde(default)]
    income: BTreeMap<FactionId, [IncomeLedger; 6]>,
}

impl World {
    pub fn new_skirmish(seed: u64, faction_names: &[&str]) -> Self {
        let entrants: Vec<(&str, Nation)> = faction_names
            .iter()
            .enumerate()
            .map(|(i, &name)| (name, Nation::by_index(i)))
            .collect();
        Self::new_skirmish_with_nations(seed, &entrants)
    }

    pub fn new_skirmish_with_nations(seed: u64, entrants: &[(&str, Nation)]) -> Self {
        Self::new_game(seed, entrants, Skirmish::default())
    }

    pub fn new_game(seed: u64, entrants: &[(&str, Nation)], settings: Skirmish) -> Self {
        let size = settings.map_size(entrants.len());
        let mut rng = Rng::from_seed(seed);
        let mut next_id = 1u32;
        let (map, generated_nodes) =
            Map::generate_skirmish(size, size, settings.landscape, &mut rng, &mut next_id);

        let starts = starting_positions(size, entrants.len(), settings.landscape);
        let mut world = Self {
            tick: Tick(0),
            seed,
            settings,
            campaign: None,
            map,
            factions: BTreeMap::new(),
            units: BTreeMap::new(),
            buildings: BTreeMap::new(),
            nodes: skirmish::outlying_nodes(generated_nodes, &starts),
            vision: BTreeMap::new(),
            winner: None,
            victory: victory::VictoryState::default(),
            next_id,
            research: BTreeMap::new(),
            allegiance_complete: BTreeSet::new(),
            construction: Vec::new(),
            commissions: BTreeMap::new(),
            flights: BTreeMap::new(),
            envoys: diplomacy::Envoys::default(),
            requests: BTreeMap::new(),
            courses: BTreeMap::new(),
            marches: BTreeMap::new(),
            trade_arrivals: trade::TradeHistory::default(),
            rare_sites: BTreeMap::new(),
            heritage: landmarks::Heritage::default(),
            city_statuses: BTreeMap::new(),
            capitals: BTreeMap::new(),
            sieges: BTreeMap::new(),
            garrisons: BTreeMap::new(),
            income: BTreeMap::new(),
        };

        for (index, (&(name, nation), &start)) in entrants.iter().zip(&starts).enumerate() {
            world.spawn_faction(FactionId(index as u8), name, nation, start);
        }
        world.seed_rares(&starts, &mut rng);
        world.recompute_borders();
        world.seed_oil(&starts);
        world.seed_landmarks(&starts, &mut rng);
        world.recompute_vision();
        world
    }

    pub const fn settings(&self) -> Skirmish {
        self.settings
    }

    pub fn rematch(&self) -> Self {
        if let Some(chapter) = self.chapter() {
            return Self::new_campaign(chapter, &self.factions[&CAMPAIGN_PLAYER].name);
        }
        let entrants: Vec<_> = self
            .factions
            .values()
            .map(|f| (f.name.as_str(), f.nation))
            .collect();
        Self::new_game(self.seed, &entrants, self.settings)
    }

    fn alloc_id(&mut self) -> EntityId {
        let id = EntityId(self.next_id);
        self.next_id += 1;
        id
    }

    fn spawn_faction(&mut self, id: FactionId, name: &str, nation: Nation, start: (i32, i32)) {
        let opening = self.settings.opening;
        self.factions.insert(
            id,
            Faction {
                id,
                name: name.to_owned(),
                nation,
                age: opening.age(),
                resources: opening.treasury(),
                tech: opening.tech(),
                council: Council::default(),
                defeated: false,
            },
        );
        self.vision
            .insert(id, VisionGrid::new(self.map.width, self.map.height));
        self.spawn_starting_base(id, start, nation);
    }

    fn spawn_starting_base(&mut self, owner: FactionId, city_tile: (i32, i32), nation: Nation) {
        for dy in -3..=3 {
            for dx in -3..=3 {
                if let Some(idx) = self.map.index(city_tile.0 + dx, city_tile.1 + dy) {
                    self.map.tiles[idx] = Terrain::Grass;
                }
            }
        }
        let capital = self.spawn_building(owner, BuildingKind::City, city_tile);
        self.capitals.insert(owner, capital);
        self.spawn_starting_workplaces(owner, city_tile);
        let (x, y) = city_tile;
        for extra in 0..i32::from(nation.spec().extra_citizens) {
            self.spawn_unit(
                owner,
                UnitKind::Citizen,
                Vec2::from_tile(x + 2, y + 1 + extra),
            );
        }
        self.spawn_unit(owner, UnitKind::Scout, Vec2::from_tile(x + 2, y));

        let local_nodes = [
            (ResourceKind::Timber, (city_tile.0 + 5, city_tile.1 - 5)),
            (ResourceKind::Metal, (city_tile.0 - 6, city_tile.1 - 2)),
            (ResourceKind::Food, (city_tile.0 + 3, city_tile.1 + 6)),
        ];
        for (kind, (nx, ny)) in local_nodes {
            if self.map.in_bounds(nx, ny) {
                let id = self.alloc_id();
                self.nodes.insert(
                    id,
                    ResourceNode {
                        id,
                        kind,
                        pos: Vec2::from_tile(nx, ny),
                        remaining: ResourceNode::STARTING_STOCK,
                    },
                );
            }
        }
    }

    fn spawn_starting_workplaces(&mut self, owner: FactionId, (x, y): (i32, i32)) {
        self.spawn_building(owner, BuildingKind::Library, (x + 3, y + 3));
        for dx in [-3, 0, 3] {
            let tile = (x + dx, y - 3);
            let farm = self.spawn_building(owner, BuildingKind::Farm, tile);
            self.spawn_starting_worker(owner, farm, tile);
        }
        let camp = self.spawn_building(owner, BuildingKind::Woodcutter, (x - 3, y + 3));
        for dy in [2, 3] {
            let tile = (x - 4, y + dy);
            if let Some(index) = self.map.index(tile.0, tile.1) {
                self.map.tiles[index] = Terrain::Forest;
            }
            self.spawn_starting_worker(owner, camp, (x - 3, y + dy));
        }
    }

    fn spawn_starting_worker(&mut self, owner: FactionId, building: EntityId, (x, y): (i32, i32)) {
        let id = self.spawn_unit(owner, UnitKind::Citizen, Vec2::from_tile(x, y));
        if let Some(worker) = self.units.get_mut(&id) {
            worker.order = Order::Work(building);
        }
    }

    fn spawn_building(
        &mut self,
        owner: FactionId,
        kind: BuildingKind,
        tile: (i32, i32),
    ) -> EntityId {
        let id = self.alloc_id();
        let building = Building {
            id,
            owner,
            kind,
            wonder: None,
            city_name: (kind == BuildingKind::City).then(|| self.found_city(owner)),
            tile,
            hp: kind.spec().max_hp,
            queue: VecDeque::new(),
            economic_city: self.economic_city_for(owner, kind, tile),
            defense_cooldown: 0,
            rally_point: None,
            repeat: None,
        };
        self.buildings.insert(id, building);
        id
    }

    fn spawn_unit(&mut self, owner: FactionId, kind: UnitKind, pos: Vec2) -> EntityId {
        let id = self.alloc_id();
        self.units.insert(
            id,
            Unit {
                id,
                owner,
                kind,
                pos,
                hp: kind.spec_in(self.factions[&owner].age).max_hp,
                cooldown: 0,
                service: Service::default(),
                order: Order::Idle,
            },
        );
        id
    }

    pub fn population_used(&self, owner: FactionId) -> u16 {
        self.committed_unit_kinds(owner)
            .map(|kind| kind.spec().pop_cost)
            .sum()
    }

    pub fn wonder_points(&self, owner: FactionId) -> u16 {
        self.buildings
            .values()
            .filter(|b| b.owner == owner)
            .filter_map(|b| b.wonder.map(|w| w.spec().points))
            .sum()
    }

    pub fn population_cap(&self, owner: FactionId) -> u16 {
        let base: u16 = self
            .buildings
            .values()
            .filter(|b| b.owner == owner && self.city_usable(b.id))
            .map(|b| {
                if let Some(wonder) = b.wonder {
                    return self.factions[&owner].wonder_benefits(wonder).population;
                }
                let homes = if b.kind == BuildingKind::City {
                    self.city_development(b.id)
                        .map_or(0, |d| d.tier().population_bonus())
                } else {
                    0
                };
                b.kind.spec().pop_cap + homes
            })
            .sum();
        let bonus = self.factions.get(&owner).map_or(0, |f| {
            f.tech.pop_cap_bonus()
                + if f.council.has(Law::RoyalGuard) {
                    Law::POPULATION_BONUS
                } else {
                    0
                }
        });
        base + bonus
    }

    pub fn step(&mut self, commands: &[(FactionId, Command)]) -> TickReport {
        if self.winner.is_some() {
            return TickReport::default();
        }
        self.tick = self.tick.next();
        let mut report = TickReport::default();
        self.advance_talks(&mut report);
        self.requests
            .retain(|_, request| request.remaining(self.tick) > 0);
        self.apply_batch(
            commands.iter().map(|(actor, cmd)| (*actor, cmd)),
            &mut report,
        );
        self.step_economy();
        self.step_training(&mut report);
        self.step_units(&mut report);
        self.step_watchtowers(&mut report);
        self.record_battle(&report.strikes);
        self.respond_to_fire(&report.strikes);
        self.treat_wounded();
        self.step_flights(&mut report);
        self.step_attrition();
        self.cleanup_destroyed();
        self.step_captures();
        self.step_rare_income();
        self.step_landmarks(&mut report);
        self.step_construction(&mut report);
        self.step_wonders(&mut report);
        self.step_research(&mut report);
        self.step_councils(&mut report);
        if self.tick.0.is_multiple_of(4) {
            self.recompute_vision();
        }
        self.update_campaign();
        self.update_victory();
        report
    }

    pub fn visibility_at(&self, viewer: FactionId, tx: i32, ty: i32) -> Visibility {
        self.vision
            .get(&viewer)
            .map_or(Visibility::Unexplored, |g| g.at(tx, ty))
    }

    pub fn recompute_vision(&mut self) {
        let teams = self.settings.teams;
        for grid in self.vision.values_mut() {
            grid.decay_to_explored();
        }
        for building in self.buildings.values() {
            if !self.city_usable(building.id) {
                continue;
            }
            for (_, grid) in self
                .vision
                .iter_mut()
                .filter(|(id, _)| teams.allied(building.owner, **id))
            {
                grid.reveal_circle(
                    &self.map,
                    building.tile.0,
                    building.tile.1,
                    building.kind.spec().vision_radius,
                );
            }
        }
        for unit in self.units.values() {
            let (tx, ty) = unit.pos.to_tile();
            let radius = self.sight_radius(unit);
            for (_, grid) in self
                .vision
                .iter_mut()
                .filter(|(id, _)| teams.allied(unit.owner, **id))
            {
                grid.reveal_circle(&self.map, tx, ty, radius);
            }
        }
        self.reveal_surveys();
        self.update_sightings();
        self.chart_landmarks();
    }

    /// Applies the order immediately without advancing the simulation clock.
    pub fn apply_command(&mut self, actor: FactionId, cmd: &Command) -> TickReport {
        let mut report = TickReport::default();
        self.apply_batch([(actor, cmd)], &mut report);
        report
    }

    fn apply_batch<'a>(
        &mut self,
        commands: impl IntoIterator<Item = (FactionId, &'a Command)>,
        report: &mut TickReport,
    ) {
        for (actor, cmd) in commands {
            if self.can_act(actor) {
                self.dispatch_command(actor, cmd, report);
            }
        }
    }

    fn can_act(&self, actor: FactionId) -> bool {
        self.winner.is_none() && self.factions.get(&actor).is_some_and(|f| !f.defeated)
    }

    fn dispatch_command(&mut self, actor: FactionId, cmd: &Command, report: &mut TickReport) {
        match cmd {
            Command::Manage(order) => self.manage(actor, order, report),
            Command::Move { units, target } | Command::AttackMove { units, target } => {
                self.march(actor, units, March::direct(cmd, *target));
            }
            Command::Attack { units, target } => self.order_attack(actor, units, *target),
            Command::Gather { units, node } => self.order_gather(actor, units, *node),
            Command::Train { building, kind } => self.try_train(actor, *building, *kind),
            Command::Build { kind, tile } => {
                self.try_build(actor, *kind, *tile);
            }
            Command::BuildWonder { kind, tile } => {
                self.try_build_wonder(actor, *kind, *tile, report)
            }
            Command::SetRally { building, target } => self.set_rally(actor, *building, *target),
            Command::Research(order) => self.apply_research_order(actor, *order),
            Command::AdvanceAge => self.try_advance_age(actor),
            Command::Work { units, building } => self.order_work(actor, units, *building),
            Command::Construct {
                builder,
                kind,
                tile,
            } => self.start_construction(actor, *builder, *kind, *tile),
            Command::DeployMerchant { merchant, site } => {
                self.order_merchant(actor, *merchant, *site)
            }
            Command::Shelter { city, order } => self.apply_shelter_order(actor, *city, order),
        }
    }

    fn order_attack(&mut self, actor: FactionId, units: &[EntityId], target: EntityId) {
        let owner = self
            .units
            .get(&target)
            .map(|u| u.owner)
            .or_else(|| self.buildings.get(&target).map(|b| b.owner));
        if owner.is_some_and(|id| !self.hostile(actor, id)) {
            return;
        }
        for id in units {
            if let Some(u) = self.units.get(id)
                && u.owner == actor
                && u.kind.spec().attack > 0
            {
                self.issue_order(*id, Order::Attack(target), None);
            }
        }
    }

    fn order_gather(&mut self, actor: FactionId, units: &[EntityId], node: EntityId) {
        let known = self
            .known_deposits(actor)
            .find(|d| d.id == node)
            .map(|d| d.pos);
        let nearby = || {
            let deposit = self.nodes.get(&node)?;
            units
                .iter()
                .filter_map(|id| self.units.get(id))
                .any(|u| u.owner == actor && self.sees_target(u, deposit.pos))
                .then_some(deposit.pos)
        };
        let Some(goal) = known.or_else(nearby) else {
            return;
        };
        for id in units {
            if self
                .units
                .get(id)
                .is_some_and(|u| u.owner == actor && u.kind == UnitKind::Citizen)
            {
                self.issue_order(*id, Order::Gather(node), Some(goal));
            }
        }
    }

    fn order_work(&mut self, actor: FactionId, units: &[EntityId], target: EntityId) {
        let Some(building) = self.buildings.get(&target).filter(|b| b.owner == actor) else {
            return;
        };
        let Some(slots) = self.worker_slots(building.id) else {
            return;
        };
        let order = Order::Work(target);
        let goal = building.center();
        let mut openings = slots.available();
        for id in units {
            if openings == 0 {
                break;
            }
            if let Some(unit) = self.units.get(id)
                && unit.owner == actor
                && unit.kind == UnitKind::Citizen
                && unit.order != order
            {
                self.issue_order(*id, order, Some(goal));
                openings -= 1;
            }
        }
    }

    fn unit_commitments(&self, owner: FactionId, kind: UnitKind) -> usize {
        self.committed_unit_kinds(owner)
            .filter(|&entry| entry == kind)
            .count()
    }

    pub(crate) fn committed_unit_kinds(&self, owner: FactionId) -> impl Iterator<Item = UnitKind> {
        let living = self
            .units
            .values()
            .filter(move |u| u.owner == owner)
            .map(|u| u.kind);
        let queued = self
            .buildings
            .values()
            .filter(move |b| b.owner == owner)
            .flat_map(|b| &b.queue)
            .map(|order| order.kind);
        let sheltered = self
            .garrisons
            .values()
            .flat_map(|units| units.values())
            .filter(move |unit| unit.owner == owner)
            .map(|unit| unit.kind);
        living
            .chain(queued)
            .chain(sheltered)
            .chain(self.in_transit(owner))
    }

    fn try_build(
        &mut self,
        actor: FactionId,
        kind: BuildingKind,
        tile: (i32, i32),
    ) -> Option<EntityId> {
        if kind == BuildingKind::Wonder
            || kind.requires_builder()
            || !self.can_place_building(actor, kind, tile)
        {
            return None;
        }
        let cost = self.site_cost(actor, kind, tile);
        if !self.factions.get_mut(&actor)?.resources.spend(cost) {
            return None;
        }
        let id = self.spawn_building(actor, kind, tile);
        self.recompute_borders();
        Some(id)
    }

    fn step_economy(&mut self) {
        if !self.tick.0.is_multiple_of(ECONOMY_INTERVAL) {
            return;
        }
        for building in self.buildings.values() {
            if !self.city_usable(building.id) {
                continue;
            }
            let rates = self.building_rates(building);
            let Some(faction) = self.factions.get_mut(&building.owner) else {
                continue;
            };
            for kind in ResourceKind::ALL {
                let amount = rate_amount(rates.amount(kind), self.tick);
                if amount > 0 {
                    credit_income(faction, &mut self.income, kind, amount, self.tick);
                }
            }
        }
    }

    fn step_units(&mut self, report: &mut TickReport) {
        let ids: Vec<EntityId> = self.units.keys().copied().collect();
        for id in ids {
            self.step_single_unit(id, report);
        }
    }

    fn step_single_unit(&mut self, id: EntityId, report: &mut TickReport) {
        let Some(unit) = self.units.get_mut(&id) else {
            return;
        };
        if unit.hp <= 0 || self.factions.get(&unit.owner).is_none_or(|f| f.defeated) {
            return;
        }
        unit.cooldown = unit.cooldown.saturating_sub(1);
        let unit = unit.clone();
        match unit.order {
            Order::Idle => self.step_idle(&unit),
            Order::Duty(duty) => self.step_duty(&unit, duty, report),
            Order::MoveTo(target) => self.step_move(&unit, target),
            Order::Gather(node_id) => self.step_gather(id, &unit, node_id, unit.cooldown),
            Order::Attack(target_id) => self.step_attack(&unit, target_id, report),
            Order::AttackMove {
                destination,
                target,
            } => self.step_attack_move(&unit, destination, target, report),
            Order::Work(building) => self.step_work(&unit, building),
            Order::Garrison { city, resume } => self.step_garrison(&unit, city, resume),
            Order::Construct
            | Order::DeployMerchant {
                deployment: MerchantDeployment::Trading,
                ..
            } => {}
            Order::Trade(route) => self.step_trade(&unit, route),
            Order::Fish(shoal) => self.step_fishing(&unit, shoal),
            Order::DeployMerchant { site, deployment } => {
                self.step_merchant(&unit, site, deployment)
            }
        }
    }

    fn step_move(&mut self, unit: &Unit, destination: Vec2) {
        if self.advance_toward(unit, destination) {
            self.finish_leg(unit.id);
        }
    }

    fn step_work(&mut self, worker: &Unit, target: EntityId) {
        let workplace = self
            .buildings
            .get(&target)
            .filter(|building| building.owner == worker.owner && building.hp > 0)
            .and_then(|building| Some((building.center(), building.kind.worker_resource()?)));
        let Some((pos, resource)) = workplace else {
            if let Some(unit) = self.units.get_mut(&worker.id) {
                unit.order = Order::Idle;
            }
            return;
        };
        if !self.worker_in_reach(worker, pos) {
            self.approach_target(worker, pos, FIXED_SCALE);
            return;
        }
        self.courses.remove(&worker.id);
        if self.tick.0.is_multiple_of(ECONOMY_INTERVAL) {
            let rate = self.workplace_rate(&self.buildings[&target], OPENING_INCOME_RATE);
            if let Some(faction) = self.factions.get_mut(&worker.owner) {
                credit_production(faction, &mut self.income, resource, rate, self.tick);
            }
        }
    }

    fn effective_speed(&self, unit: &Unit) -> i32 {
        let speed = self.unit_spec(unit).speed_per_tick;
        let base = self.march_pace(unit).map_or(speed, |pace| pace.min(speed));
        let pct = self
            .factions
            .get(&unit.owner)
            .map_or(100, |f| f.nation.spec().speed_pct);
        let divisor = if self.embarked(unit) { 200 } else { 100 };
        let (x, y) = unit.pos.to_tile();
        let rail = if !unit.kind.is_vessel()
            && self.map.owner_at(x, y) == Some(unit.owner)
            && self.factions[&unit.owner].council.has(Law::RailNetwork)
        {
            Law::RAIL_BONUS
        } else {
            0
        };
        let road = if self.road_for(unit).is_some() {
            ROAD_SPEED_BONUS
        } else {
            0
        };
        ((base * pct * (100 + rail + road)) / (divisor * 100)).max(1)
    }

    fn step_idle(&mut self, unit: &Unit) {
        if self.tick.0.is_multiple_of(ECONOMY_INTERVAL) {
            if unit.kind.trade_terminal().is_some() {
                self.start_trade(unit);
                return;
            }
            if unit.kind == UnitKind::FishingBoat {
                self.start_fishing(unit);
                return;
            }
        }
        let id = unit.id;
        if !unit.kind.is_combatant() || self.embarked(unit) || !self.tick.0.is_multiple_of(4) {
            return;
        }
        let reach = AGGRO_RANGE.max(self.unit_spec(unit).range);
        let target = self
            .units
            .values()
            .filter(|other| {
                self.hostile(other.owner, unit.owner)
                    && other.hp > 0
                    && unit.pos.within(other.pos, reach)
                    && self.sees_target(unit, other.pos)
                    && self.attack_position(unit, other.pos).is_some()
            })
            .min_by_key(|other| unit.pos.distance_sq(other.pos))
            .map(|other| other.id);
        if let (Some(enemy_id), Some(u)) = (target, self.units.get_mut(&id)) {
            u.order = Order::Attack(enemy_id);
        }
    }

    fn step_gather(&mut self, id: EntityId, unit: &Unit, node_id: EntityId, cooldown: u16) {
        if let Some(pos) = self.last_deposit(unit.owner, node_id)
            && !self.sees_target(unit, pos)
        {
            self.step_move(unit, pos);
            return;
        }
        let Some(node) = self.nodes.get(&node_id).cloned() else {
            if let Some(u) = self.units.get_mut(&id) {
                u.order = Order::Idle;
            }
            return;
        };
        if !self.in_gathering_range(unit, node.pos) {
            self.approach_target(unit, node.pos, GATHER_RANGE);
            return;
        }
        self.courses.remove(&id);
        if cooldown == 0 {
            let requested = node.remaining.min(GATHER_AMOUNT);
            let taken = self.factions.get_mut(&unit.owner).map_or(0, |faction| {
                credit_income(faction, &mut self.income, node.kind, requested, self.tick)
            });
            if let Some(n) = self.nodes.get_mut(&node_id) {
                n.remaining -= taken;
            }
            if let Some(u) = self.units.get_mut(&id) {
                u.cooldown = unit.kind.spec().cooldown_ticks;
            }
        }
    }

    // Pursuit only advances toward the assigned slot, so a retreating enemy cannot
    // drag the formation indefinitely away from its destination.
    fn step_attack_move(
        &mut self,
        unit: &Unit,
        destination: Vec2,
        current_target: Option<EntityId>,
        report: &mut TickReport,
    ) {
        if self.embarked(unit) {
            self.step_move(unit, destination);
            return;
        }
        let target = self.pursuit_target(unit, destination, current_target);
        if let Some(u) = self.units.get_mut(&unit.id) {
            u.order = Order::AttackMove {
                destination,
                target,
            };
        }
        if let Some(target) = target {
            self.step_attack(unit, target, report);
        } else {
            self.step_move(unit, destination);
        }
    }

    fn pursuit_target(
        &self,
        unit: &Unit,
        destination: Vec2,
        current_target: Option<EntityId>,
    ) -> Option<EntityId> {
        let range = self.unit_spec(unit).range;
        let eligible = |owner: FactionId, hp: i32, pos: Vec2| {
            let (x, y) = pos.to_tile();
            self.hostile(owner, unit.owner)
                && hp > 0
                && unit.pos.distance(pos) <= AGGRO_RANGE.max(range)
                && self.visibility_at(unit.owner, x, y) == Visibility::Visible
                && (unit.pos.distance(pos) <= range
                    || pos.distance_sq(destination) < unit.pos.distance_sq(destination)
                        && self.attack_position(unit, pos).is_some())
        };
        let retained = current_target.and_then(|id| {
            self.units
                .get(&id)
                .map(|u| (u.owner, u.hp, u.pos))
                .or_else(|| self.buildings.get(&id).map(|b| (b.owner, b.hp, b.center())))
                .filter(|&(owner, hp, pos)| eligible(owner, hp, pos))
                .map(|_| id)
        });
        if self.tick.0.is_multiple_of(4) {
            self.units
                .values()
                .filter(|other| eligible(other.owner, other.hp, other.pos))
                .min_by_key(|other| {
                    (
                        Some(other.id) != retained,
                        unit.pos.distance_sq(other.pos),
                        other.id,
                    )
                })
                .map(|other| other.id)
                .or_else(|| {
                    self.buildings
                        .values()
                        .filter(|building| eligible(building.owner, building.hp, building.center()))
                        .min_by_key(|building| {
                            (
                                Some(building.id) != retained,
                                unit.pos.distance_sq(building.center()),
                                building.id,
                            )
                        })
                        .map(|building| building.id)
                })
        } else {
            retained
        }
    }

    fn step_attack(&mut self, unit: &Unit, target_id: EntityId, report: &mut TickReport) {
        let id = unit.id;
        if let Some(center) = self.last_structure(unit.owner, target_id)
            && !self.sees_target(unit, center)
        {
            self.step_move(unit, center);
            return;
        }
        if let Some(center) = self.infantry_capture_target(unit, target_id) {
            if self.embarked(unit) || !in_capture_range(center, unit.pos) {
                self.step_move(unit, center);
            } else if let Some(u) = self.units.get_mut(&id) {
                u.order = Order::Idle;
            }
            return;
        }
        self.engage(unit, target_id, report);
    }

    fn engage(&mut self, unit: &Unit, target_id: EntityId, report: &mut TickReport) {
        let id = unit.id;
        let target_pos = self.hostile_position(unit.owner, target_id);
        let spec = self.unit_spec(unit);
        let approach = target_pos
            .filter(|&p| spec.attack > 0 && self.sees_target(unit, p))
            .and_then(|p| self.attack_position(unit, p).map(|goal| (p, goal)));
        let Some((target_pos, goal)) = approach else {
            if let Some(u) = self.units.get_mut(&id) {
                u.order = Order::Idle;
            }
            return;
        };
        if self.embarked(unit) {
            self.step_move(unit, goal);
            return;
        }
        let within_reach = self.in_attack_range(unit, target_pos);
        if !matches!(unit.order, Order::Duty(_)) {
            if goal == target_pos {
                self.approach_target(unit, target_pos, spec.range);
            } else if !within_reach {
                self.advance_toward(unit, goal);
            }
        }
        if within_reach && unit.cooldown == 0 {
            self.resolve_attack(unit, target_id, report);
            if let Some(u) = self.units.get_mut(&id) {
                u.cooldown = spec.cooldown_ticks;
            }
        }
    }

    fn infantry_capture_target(&self, unit: &Unit, target_id: EntityId) -> Option<Vec2> {
        if !unit.kind.can_capture() {
            return None;
        }
        let status = self.visible_city_status(unit.owner, target_id)?;
        (status != CityStatus::Secure).then(|| self.buildings[&target_id].center())
    }

    fn cleanup_destroyed(&mut self) {
        self.units.retain(|_, u| u.hp > 0);
        self.courses
            .retain(|id, _| self.units.get(id).is_some_and(|u| u.order != Order::Idle));
        self.marches
            .retain(|id, _| self.units.get(id).is_some_and(formation::marching));
        let prev_buildings = self.buildings.len();
        self.buildings
            .retain(|_, b| b.hp > 0 || b.kind == BuildingKind::City);
        self.nodes.retain(|_, n| n.remaining > 0);
        if self.buildings.len() != prev_buildings {
            self.recompute_borders();
        }
    }

    pub fn checksum(&self) -> [u8; 32] {
        #[expect(clippy::expect_used, reason = "derived Serialize on World cannot fail")]
        let bytes = postcard::to_allocvec(self).expect("World serialization cannot fail");
        *blake3::hash(&bytes).as_bytes()
    }
}

fn credit_production(
    faction: &mut Faction,
    ledgers: &mut BTreeMap<FactionId, [IncomeLedger; 6]>,
    kind: ResourceKind,
    rate: i32,
    tick: Tick,
) {
    let rate = production_rate(faction, kind, rate, RatePeriod::Window);
    credit_income(faction, ledgers, kind, rate_amount(rate, tick), tick);
}

#[derive(Clone, Copy)]
enum RatePeriod {
    Second,
    Window,
}

fn production_rate(faction: &Faction, kind: ResourceKind, rate: i32, period: RatePeriod) -> i32 {
    let cycles = match period {
        RatePeriod::Second => INCOME_SECONDS as i32,
        RatePeriod::Window => 1,
    };
    let base = rate * faction.tech.economy_percent() / 100;
    faction.nation.yield_rate(kind, base * cycles)
}

fn rate_amount(rate: i32, tick: Tick) -> i32 {
    let second = ((tick.0 / ECONOMY_INTERVAL - 1) % INCOME_SECONDS) as i32;
    let period = INCOME_SECONDS as i32;
    rate * (second + 1) / period - rate * second / period
}

fn starting_positions(map_size: i32, count: usize, landscape: Landscape) -> Vec<(i32, i32)> {
    let margin = landscape.starting_margin();
    let far = map_size - margin - 1;
    let mid = map_size / 2;
    let bend = if landscape == Landscape::Riverlands {
        12
    } else {
        0
    };
    let slots = [
        (margin, margin),
        (far, far),
        (far, margin),
        (margin, far),
        (mid - bend, margin),
        (mid + bend, far),
        (margin, mid),
        (far, mid),
    ];
    slots.into_iter().take(count).collect()
}

#[cfg(test)]
mod classical_military_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tech::TechTrack;

    #[test]
    fn capped_gather_debits_only_paid_resources() {
        let mut world = World::new_skirmish(7, &["Rome"]);
        let owner = FactionId(0);
        let worker = world
            .units
            .values()
            .find(|u| u.kind == UnitKind::Citizen)
            .unwrap()
            .id;
        let node = world
            .nodes
            .values()
            .find(|n| n.kind == ResourceKind::Timber)
            .unwrap()
            .id;
        world.units.get_mut(&worker).unwrap().pos = world.nodes[&node].pos;
        let unit = world.units[&worker].clone();
        let before = world.nodes[&node].remaining;
        let bank = world.factions[&owner].resources.timber;
        world.step_gather(worker, &unit, node, 0);
        world.step_gather(worker, &unit, node, 0);
        assert_eq!(before - world.nodes[&node].remaining, GATHER_AMOUNT);
        assert_eq!(
            world.factions[&owner].resources.timber - bank,
            GATHER_AMOUNT
        );
        assert!(world.commerce_income(owner)[ResourceKind::Timber as usize].capped);
    }

    #[test]
    fn upgrade_retains_income_and_knowledge_is_uncapped() {
        let mut world = World::new_skirmish(7, &["Rome"]);
        let owner = FactionId(0);
        let faction = world.factions.get_mut(&owner).unwrap();
        faction.resources.wealth += 30;
        credit_income(faction, &mut world.income, ResourceKind::Food, 8, Tick(0));
        credit_income(
            faction,
            &mut world.income,
            ResourceKind::Knowledge,
            200,
            Tick(0),
        );
        world.factions.get_mut(&owner).unwrap().tech.commerce = 1;
        let readings = world.commerce_income(owner);
        assert_eq!(readings[0].earned, 8);
        assert_eq!(readings[0].limit, Some(100));
        assert_eq!(readings[ResourceKind::Wealth as usize].earned, 0);
        assert_eq!(readings[ResourceKind::Knowledge as usize].earned, 200);
        assert_eq!(readings[ResourceKind::Knowledge as usize].limit, None);
    }

    #[test]
    fn income_accounting_is_deterministic_in_lockstep() {
        let mut a = World::new_skirmish(42, &["Rome", "Egypt"]);
        let mut b = a.clone();
        for _ in 0..35 * TICKS_PER_SECOND {
            a.step(&[]);
            b.step(&[]);
        }
        assert_eq!(
            a.commerce_income(FactionId(0)),
            b.commerce_income(FactionId(0))
        );
        assert_eq!(a.checksum(), b.checksum());
    }

    #[test]
    fn small_town_starts_with_a_scout_and_staffed_economy() {
        let mut world = World::new_skirmish_with_nations(17, &[("Player", Nation::Rome)]);
        let owner = FactionId(0);
        let kinds: Vec<_> = world.units.values().map(|u| u.kind).collect();
        assert_eq!(
            kinds,
            [
                UnitKind::Citizen,
                UnitKind::Citizen,
                UnitKind::Citizen,
                UnitKind::Citizen,
                UnitKind::Citizen,
                UnitKind::Scout
            ]
        );
        let buildings: Vec<_> = world.buildings.values().map(|b| b.kind).collect();
        assert_eq!(
            buildings,
            [
                BuildingKind::City,
                BuildingKind::Library,
                BuildingKind::Farm,
                BuildingKind::Farm,
                BuildingKind::Farm,
                BuildingKind::Woodcutter
            ]
        );
        let before = world.factions[&owner].resources;
        for _ in 0..30 * TICKS_PER_SECOND {
            world.step(&[]);
        }
        let after = world.factions[&owner].resources;
        assert_eq!(after.food - before.food, 40);
        assert_eq!(after.timber - before.timber, 30);
    }

    #[test]
    fn farm_slot_is_reserved_and_reopens_when_worker_leaves() {
        let mut world = World::new_skirmish_with_nations(17, &[("Player", Nation::Rome)]);
        let owner = FactionId(0);
        let farm = world
            .buildings
            .values()
            .find(|b| b.kind == BuildingKind::Farm)
            .unwrap()
            .id;
        let mut workers = world
            .units
            .values()
            .filter(|u| u.kind == UnitKind::Citizen)
            .map(|u| u.id);
        let resident = workers.next().unwrap();
        let first = workers.next().unwrap();
        let second = workers.next().unwrap();
        let work = Command::Work {
            units: vec![first, second],
            building: farm,
        };
        world.step(&[(owner, work.clone())]);
        assert_ne!(world.units[&first].order, Order::Work(farm));
        world.step(&[
            (
                owner,
                Command::Move {
                    units: vec![resident],
                    target: Vec2::from_tile(15, 15),
                },
            ),
            (owner, work),
        ]);
        assert_eq!(world.units[&first].order, Order::Work(farm));
        assert_ne!(world.units[&second].order, Order::Work(farm));
        for _ in 0..30 * TICKS_PER_SECOND {
            world.step(&[]);
        }
        let before = world.factions[&owner].resources.food;
        for _ in 0..30 * TICKS_PER_SECOND {
            world.step(&[]);
        }
        assert_eq!(world.factions[&owner].resources.food - before, 30);
    }

    #[test]
    fn identical_seeds_and_commands_produce_identical_checksums() {
        let mut a = World::new_skirmish(42, &["Rome", "Egypt"]);
        let mut b = World::new_skirmish(42, &["Rome", "Egypt"]);
        assert_eq!(a.checksum(), b.checksum());

        let unit_id = a
            .units
            .values()
            .find(|u| u.owner == FactionId(0))
            .unwrap()
            .id;
        let cmd = vec![(
            FactionId(0),
            Command::Move {
                units: vec![unit_id],
                target: Vec2::from_tile(20, 20),
            },
        )];
        for _ in 0..50 {
            a.step(&cmd);
            b.step(&cmd);
        }
        assert_eq!(a.checksum(), b.checksum());
    }

    #[test]
    fn citizen_gathers_resources_from_node() {
        let mut world = World::new_skirmish(7, &["Greece", "Persia"]);
        let (citizen, citizen_pos) = world
            .units
            .values()
            .find(|u| u.owner == FactionId(0) && u.kind == UnitKind::Citizen)
            .map(|u| (u.id, u.pos))
            .unwrap();
        let node = world
            .nodes
            .values()
            .filter(|n| n.kind == ResourceKind::Timber)
            .min_by_key(|n| citizen_pos.distance_sq(n.pos))
            .unwrap()
            .id;
        let before = world.factions[&FactionId(0)].resources.timber;

        world.step(&[(
            FactionId(0),
            Command::Gather {
                units: vec![citizen],
                node,
            },
        )]);
        for _ in 0..120 {
            world.step(&[]);
        }
        assert!(world.factions[&FactionId(0)].resources.timber > before);
    }

    #[test]
    fn building_and_training_consumes_resources_and_spawns_unit() {
        let mut world = World::new_skirmish(99, &["Rome", "Carthage"]);
        let city_tile = world
            .buildings
            .values()
            .find(|b| b.owner == FactionId(0) && b.kind == BuildingKind::City)
            .unwrap()
            .tile;
        let build_tile = (city_tile.0 + 3, city_tile.1);
        world.step(&[(
            FactionId(0),
            Command::Build {
                kind: BuildingKind::Barracks,
                tile: build_tile,
            },
        )]);
        let barracks_id = world
            .buildings
            .values()
            .find(|b| b.owner == FactionId(0) && b.kind == BuildingKind::Barracks)
            .expect("barracks should be built")
            .id;

        let count_before = world
            .units
            .values()
            .filter(|u| u.owner == FactionId(0) && u.kind == UnitKind::Hoplite)
            .count();

        world.step(&[(
            FactionId(0),
            Command::Train {
                building: barracks_id,
                kind: UnitKind::Hoplite,
            },
        )]);
        for _ in 0..UnitKind::Hoplite.spec().train_ticks + 2 {
            world.step(&[]);
        }
        let count_after = world
            .units
            .values()
            .filter(|u| u.owner == FactionId(0) && u.kind == UnitKind::Hoplite)
            .count();
        assert_eq!(count_after, count_before + 1);
    }

    #[test]
    fn hostile_borders_damage_invaders_only_after_allegiance() {
        let mut world = World::new_skirmish(5, &["Rome", "Egypt"]);
        let defender = FactionId(1);
        let center = world.buildings[&world.capitals[&defender]].center();
        let invader = world.spawn_unit(FactionId(0), UnitKind::Hoplite, center);
        let hp_before = world.units[&invader].hp;
        for _ in 0..ATTRITION_INTERVAL {
            world.step(&[]);
        }
        assert_eq!(world.units[&invader].hp, hp_before);
        world.allegiance_complete.insert(defender);
        for _ in 0..ATTRITION_INTERVAL {
            world.step(&[]);
        }
        assert!(world.units[&invader].hp < hp_before);
    }

    #[test]
    fn classical_requires_two_completed_technologies_then_finishes_on_time() {
        let mut world = World::new_skirmish(11, &["Rome"]);
        let owner = FactionId(0);
        world.step(&[(owner, Command::research(TechTrack::Military))]);
        for _ in 1..267 {
            world.step(&[]);
        }
        let food = world.factions[&owner].resources.food;
        world.step(&[
            (owner, Command::research(TechTrack::Commerce)),
            (owner, Command::AdvanceAge),
        ]);
        assert_eq!(world.factions[&owner].tech.commerce, 0);
        assert_eq!(world.factions[&owner].resources.food, food - 60);
        assert_eq!(world.research_jobs(owner).count(), 1);
        for _ in 1..267 {
            world.step(&[]);
        }
        world.factions.get_mut(&owner).unwrap().resources.food = 250;
        world.step(&[(owner, Command::AdvanceAge), (owner, Command::AdvanceAge)]);
        assert_eq!(world.factions[&owner].resources.food, 0);
        for _ in 1..533 {
            world.step(&[]);
        }
        assert_eq!(world.factions[&owner].age, Age::Ancient);
        world.step(&[]);
        assert_eq!(world.factions[&owner].age, Age::Classical);
    }

    #[test]
    fn one_library_finishes_projects_in_order() {
        let mut world = World::new_skirmish(19, &["Rome"]);
        let owner = FactionId(0);
        world.step(&[
            (owner, Command::research(TechTrack::Science)),
            (owner, Command::research(TechTrack::Civic)),
            (owner, Command::research(TechTrack::Science)),
        ]);
        assert_eq!(world.factions[&owner].resources.timber, 130);
        for _ in 1..267 {
            world.step(&[]);
        }
        assert_eq!(world.factions[&owner].tech.science, 1);
        assert_eq!(world.factions[&owner].tech.civic, 0);
        for _ in 0..242 {
            world.step(&[]);
        }
        assert_eq!(world.factions[&owner].tech.civic, 0);
        world.step(&[]);
        assert_eq!(world.factions[&owner].tech.civic, 1);
    }

    #[test]
    fn destroying_a_library_discards_its_projects() {
        let mut world = World::new_skirmish(19, &["Rome"]);
        let owner = FactionId(0);
        world.step(&[(owner, Command::research(TechTrack::Civic))]);

        let library = world
            .buildings
            .values_mut()
            .find(|b| b.kind == BuildingKind::Library)
            .unwrap();
        library.hp = 0;
        for _ in 0..267 {
            world.step(&[]);
        }
        assert_eq!(world.factions[&owner].tech.civic, 0);
        assert_eq!(world.research_jobs(owner).count(), 0);
    }

    #[test]
    fn two_libraries_complete_projects_in_parallel() {
        let mut world = World::new_skirmish(19, &["Rome"]);
        let owner = FactionId(0);
        world.spawn_building(owner, BuildingKind::Library, (8, 14));
        world.step(&[
            (owner, Command::research(TechTrack::Military)),
            (owner, Command::research(TechTrack::Civic)),
        ]);
        for _ in 1..267 {
            world.step(&[]);
        }
        let tech = world.factions[&owner].tech;
        assert_eq!((tech.military, tech.civic), (1, 1));
    }

    #[test]
    fn library_research_requires_library_and_expands_civic_borders() {
        let mut world = World::new_skirmish(19, &["Rome"]);
        let library = world
            .buildings
            .values()
            .find(|b| b.owner == FactionId(0) && b.kind == BuildingKind::Library)
            .unwrap()
            .id;
        world.buildings.remove(&library);
        world.factions.get_mut(&FactionId(0)).unwrap().resources =
            Resources::new(500, 500, 500, 500, 500, 0);
        world.step(&[(FactionId(0), Command::research(TechTrack::Civic))]);
        assert_eq!(world.factions[&FactionId(0)].resources.food, 500);
        assert_eq!(world.factions[&FactionId(0)].tech.civic, 0);

        let city = world
            .buildings
            .values()
            .find(|b| b.owner == FactionId(0) && b.kind == BuildingKind::City)
            .unwrap()
            .tile;
        world.step(&[(
            FactionId(0),
            Command::Build {
                kind: BuildingKind::Library,
                tile: (city.0 + 3, city.1),
            },
        )]);
        let tiles_before = world
            .map
            .owners
            .iter()
            .filter(|&&o| o == Some(FactionId(0)))
            .count();
        world.step(&[(FactionId(0), Command::research(TechTrack::Civic))]);
        assert_eq!(world.factions[&FactionId(0)].tech.civic, 0);
        for _ in 1..267 {
            world.step(&[]);
        }
        let tiles_after = world
            .map
            .owners
            .iter()
            .filter(|&&o| o == Some(FactionId(0)))
            .count();
        assert_eq!(world.factions[&FactionId(0)].tech.civic, 1);
        assert!(tiles_after > tiles_before);
    }

    #[test]
    fn infantry_attack_occupies_a_breached_city_without_winning() {
        let (owner, defender) = (FactionId(0), FactionId(1));
        let mut world = World::new_skirmish(23, &["Rome", "Egypt"]);
        let enemy_city = world.capitals[&defender];
        let city = world.buildings.get_mut(&enemy_city).unwrap();
        city.hp = 10;
        let pos = city.center();
        let attacker = world.spawn_unit(owner, UnitKind::Hoplite, pos);
        world.step(&[(
            owner,
            Command::Attack {
                units: vec![attacker],
                target: enemy_city,
            },
        )]);

        assert_eq!(world.buildings[&enemy_city].owner, defender);
        assert_eq!(
            world.city_status(enemy_city),
            Some(CityStatus::Occupied {
                occupier: owner,
                remaining_ticks: 120 * TICKS_PER_SECOND as u64
            })
        );
        assert_eq!(world.winner, None);
    }

    #[test]
    fn chinese_start_with_an_extra_citizen() {
        let world = World::new_skirmish_with_nations(
            31,
            &[("Player", Nation::China), ("Rival", Nation::Rome)],
        );
        let chinese_citizens = world
            .units
            .values()
            .filter(|u| u.owner == FactionId(0) && u.kind == UnitKind::Citizen)
            .count();
        let roman_citizens = world
            .units
            .values()
            .filter(|u| u.owner == FactionId(1) && u.kind == UnitKind::Citizen)
            .count();
        assert_eq!(chinese_citizens, roman_citizens + 1);
    }

    #[test]
    fn wonders_are_globally_unique_and_award_points() {
        let mut world = World::new_skirmish(41, &["Rome", "Egypt"]);
        for f in world.factions.values_mut() {
            f.resources = Resources::new(1000, 1000, 1000, 1000, 1000, 0);
        }
        let tile0 = world
            .buildings
            .values()
            .find(|b| b.owner == FactionId(0) && b.kind == BuildingKind::City)
            .unwrap()
            .tile;
        let tile1 = world
            .buildings
            .values()
            .find(|b| b.owner == FactionId(1) && b.kind == BuildingKind::City)
            .unwrap()
            .tile;

        world.step(&[(
            FactionId(0),
            Command::BuildWonder {
                kind: WonderKind::Pyramids,
                tile: (tile0.0 + 3, tile0.1),
            },
        )]);
        assert_eq!(world.wonder_points(FactionId(0)), 2);

        world.step(&[(
            FactionId(1),
            Command::BuildWonder {
                kind: WonderKind::Pyramids,
                tile: (tile1.0 - 3, tile1.1),
            },
        )]);
        assert_eq!(world.wonder_points(FactionId(1)), 0);
    }

    #[test]
    fn formation_move_spreads_units_and_rally_orders_trained_units() {
        let mut world = World::new_skirmish(53, &["Rome"]);
        let units: Vec<EntityId> = world
            .units
            .values()
            .filter(|u| u.owner == FactionId(0))
            .map(|u| u.id)
            .collect();
        let target = Vec2::from_tile(20, 20);
        world.step(&[(
            FactionId(0),
            Command::Move {
                units: units.clone(),
                target,
            },
        )]);
        let orders: Vec<Order> = units.iter().map(|id| world.units[id].order).collect();
        assert!(orders.len() >= 2 && orders[0] != orders[1]);

        let city = world
            .buildings
            .values()
            .find(|b| b.owner == FactionId(0) && b.kind == BuildingKind::City)
            .unwrap()
            .id;
        let rally = Vec2::from_tile(15, 15);
        world.step(&[
            (
                FactionId(0),
                Command::SetRally {
                    building: city,
                    target: rally,
                },
            ),
            (
                FactionId(0),
                Command::Train {
                    building: city,
                    kind: UnitKind::Citizen,
                },
            ),
        ]);
        for _ in 0..UnitKind::Citizen.spec().train_ticks + 2 {
            world.step(&[]);
        }
        assert!(
            world
                .units
                .values()
                .any(|u| u.order == Order::MoveTo(rally))
        );
    }

    #[test]
    fn idle_hoplite_auto_acquires_nearby_cavalry_with_counter_bonus() {
        let mut world = World::new_skirmish(61, &["Rome", "Egypt"]);
        let pos = Vec2::from_tile(24, 24);
        let hoplite = world.spawn_unit(FactionId(0), UnitKind::Hoplite, pos);
        let cavalry = world.spawn_unit(FactionId(1), UnitKind::Cavalry, Vec2::from_tile(25, 24));
        let cav_hp_before = world.units[&cavalry].hp;

        for _ in 0..8 {
            world.step(&[]);
        }
        assert_eq!(world.units[&hoplite].order, Order::Attack(cavalry));
        let damage_dealt = cav_hp_before - world.units[&cavalry].hp;
        assert!(damage_dealt > UnitKind::Hoplite.spec().attack);
    }

    #[test]
    fn supply_wagon_protects_nearby_units_from_hostile_attrition() {
        let mut world = World::new_skirmish(67, &["Rome", "Egypt"]);
        world.allegiance_complete.insert(FactionId(1));
        let enemy_city = world
            .buildings
            .values()
            .find(|b| b.owner == FactionId(1) && b.kind == BuildingKind::City)
            .unwrap()
            .tile;
        let invader = world.spawn_unit(
            FactionId(0),
            UnitKind::Hoplite,
            Vec2::from_tile(enemy_city.0 - 7, enemy_city.1),
        );
        world.spawn_unit(
            FactionId(0),
            UnitKind::SupplyWagon,
            Vec2::from_tile(enemy_city.0 - 8, enemy_city.1),
        );
        let hp_before = world.units[&invader].hp;
        for _ in 0..ATTRITION_INTERVAL {
            world.step(&[]);
        }
        assert_eq!(world.units[&invader].hp, hp_before);
    }

    #[test]
    fn siege_unit_deals_bonus_damage_to_buildings() {
        let mut world = World::new_skirmish(71, &["Rome", "Egypt"]);
        let enemy_city = world
            .buildings
            .values()
            .find(|b| b.owner == FactionId(1) && b.kind == BuildingKind::City)
            .unwrap()
            .id;
        let city_pos = world.buildings[&enemy_city].center();
        let hp_before = world.buildings[&enemy_city].hp;
        let catapult = world.spawn_unit(
            FactionId(0),
            UnitKind::Siege,
            Vec2::new(city_pos.x - FIXED_SCALE * 3, city_pos.y),
        );
        world.step(&[(
            FactionId(0),
            Command::Attack {
                units: vec![catapult],
                target: enemy_city,
            },
        )]);
        let damage = hp_before - world.buildings[&enemy_city].hp;
        assert!(damage >= UnitKind::Siege.spec().attack * 2);
    }
    #[test]
    fn attack_move_engages_and_resumes_its_slot_after_target_dies_or_escapes() {
        let mut world = World::new_skirmish(81, &["Rome", "Egypt"]);
        let owner = FactionId(0);
        let start = Vec2::from_tile(20, 20);
        let destination = Vec2::from_tile(30, 20);
        let attacker = world.spawn_unit(owner, UnitKind::Hoplite, start);
        let enemy = world.spawn_unit(FactionId(1), UnitKind::Citizen, Vec2::from_tile(21, 20));
        world.recompute_vision();
        world.apply_command(
            owner,
            &Command::AttackMove {
                units: vec![attacker],
                target: destination,
            },
        );
        let hp = world.units[&enemy].hp;
        world.step_single_unit(attacker, &mut TickReport::default());
        assert!(world.units[&enemy].hp < hp);
        assert_eq!(
            world.units[&attacker].order,
            Order::AttackMove {
                destination,
                target: Some(enemy)
            }
        );

        world.units.get_mut(&enemy).unwrap().pos = Vec2::from_tile(40, 20);
        let before = world.units[&attacker].pos;
        world.step_single_unit(attacker, &mut TickReport::default());
        assert!(
            world.units[&attacker].pos.distance_sq(destination) < before.distance_sq(destination)
        );
        assert_eq!(
            world.units[&attacker].order,
            Order::AttackMove {
                destination,
                target: None
            }
        );

        world.units.get_mut(&enemy).unwrap().pos = Vec2::from_tile(21, 20);
        world.units.get_mut(&enemy).unwrap().hp = 0;
        world.step_single_unit(attacker, &mut TickReport::default());
        assert_eq!(
            world.units[&attacker].order,
            Order::AttackMove {
                destination,
                target: None
            }
        );
    }

    #[test]
    fn attack_move_requires_vision_and_does_not_chase_away_from_destination() {
        let mut world = World::new_skirmish(82, &["Rome", "Egypt"]);
        let owner = FactionId(0);
        let attacker = world.spawn_unit(owner, UnitKind::Hoplite, Vec2::from_tile(20, 20));
        let enemy = world.spawn_unit(FactionId(1), UnitKind::Citizen, Vec2::from_tile(23, 20));
        let destination = Vec2::from_tile(30, 20);
        world.vision.get_mut(&owner).unwrap().decay_to_explored();
        world.apply_command(
            owner,
            &Command::AttackMove {
                units: vec![attacker],
                target: destination,
            },
        );
        world.step_single_unit(attacker, &mut TickReport::default());
        assert_eq!(
            world.units[&attacker].order,
            Order::AttackMove {
                destination,
                target: None
            }
        );
        world.recompute_vision();
        world.step_single_unit(attacker, &mut TickReport::default());
        assert_eq!(
            world.units[&attacker].order,
            Order::AttackMove {
                destination,
                target: Some(enemy)
            }
        );
        world.vision.get_mut(&owner).unwrap().decay_to_explored();
        world.step_single_unit(attacker, &mut TickReport::default());
        assert_eq!(
            world.units[&attacker].order,
            Order::AttackMove {
                destination,
                target: None
            }
        );
        world.units.get_mut(&enemy).unwrap().pos = Vec2::from_tile(17, 20);
        world.recompute_vision();
        let before = world.units[&attacker].pos;
        world.step_single_unit(attacker, &mut TickReport::default());
        assert!(world.units[&attacker].pos.x > before.x);
        assert_eq!(
            world.units[&attacker].order,
            Order::AttackMove {
                destination,
                target: None
            }
        );
    }

    #[test]
    fn attack_move_breaches_a_city_without_continuing_to_damage_it() {
        let mut world = World::new_skirmish(83, &["Rome", "Egypt"]);
        let owner = FactionId(0);
        let city = world
            .buildings
            .values()
            .find(|building| building.owner == FactionId(1) && building.kind == BuildingKind::City)
            .unwrap()
            .id;
        let pos = world.buildings[&city].center();
        world.units.retain(|_, unit| unit.owner != FactionId(1));
        let attacker = world.spawn_unit(owner, UnitKind::Hoplite, pos);
        let second = world.spawn_unit(owner, UnitKind::Hoplite, pos);
        let focused = world.spawn_unit(owner, UnitKind::Hoplite, pos);
        world.apply_command(
            owner,
            &Command::Attack {
                units: vec![focused],
                target: city,
            },
        );
        world.buildings.get_mut(&city).unwrap().hp = 1;
        world.recompute_vision();
        let destination = Vec2::new(pos.x + FIXED_SCALE, pos.y);
        world.apply_command(
            owner,
            &Command::AttackMove {
                units: vec![attacker, second],
                target: destination,
            },
        );
        world.step_single_unit(attacker, &mut TickReport::default());
        assert_eq!(world.city_status(city), Some(CityStatus::Breached));
        let breached_hp = world.buildings[&city].hp;
        world.step_single_unit(second, &mut TickReport::default());
        world.step_single_unit(attacker, &mut TickReport::default());
        world.step_single_unit(focused, &mut TickReport::default());
        assert_eq!(world.units[&focused].order, Order::Idle);
        assert_eq!(world.buildings[&city].hp, breached_hp);
    }
}
