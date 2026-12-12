mod capture;
mod commerce;
mod defense;
mod expansion;
mod garrison;
mod merchant;
mod movement;
mod research;
mod trade;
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
use crate::wonder::{WONDER_VICTORY_POINTS, WonderKind};

pub(crate) use self::capture::in_capture_range;
pub use self::capture::{CapitalSiege, CityStatus};
pub use self::commerce::IncomeReading;
use self::commerce::{IncomeLedger, credit_income};
#[cfg(test)]
use self::defense::ATTRITION_INTERVAL;
pub use self::defense::{AttritionField, AttritionState};
use self::expansion::ConstructionSite;
pub use self::garrison::GarrisonStatus;
use self::research::ResearchJob;
pub use self::research::{AllegianceStatus, ResearchProject};

const DEFAULT_MAP_SIZE: i32 = 48;
const GATHER_RANGE: i32 = FIXED_SCALE * 2;
const AGGRO_RANGE: i32 = FIXED_SCALE * 5;
const GATHER_AMOUNT: i32 = 8;
const ECONOMY_INTERVAL: u64 = TICKS_PER_SECOND as u64;
const OPENING_INCOME_PERIOD: i32 = 30;
const OPENING_INCOME_RATE: i32 = 10;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Faction {
    pub id: FactionId,
    pub name: String,
    pub nation: Nation,
    pub age: Age,
    pub resources: Resources,
    pub tech: TechLevels,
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
    pub order: Order,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TrainOrder {
    pub kind: UnitKind,
    pub ticks_left: u16,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Building {
    pub id: EntityId,
    pub owner: FactionId,
    pub kind: BuildingKind,
    pub wonder: Option<WonderKind>,
    pub tile: (i32, i32),
    pub hp: i32,
    pub queue: VecDeque<TrainOrder>,
    defense_cooldown: u16,
    pub rally_point: Option<Vec2>,
}

impl Building {
    pub const fn center(&self) -> Vec2 {
        Vec2::from_tile(self.tile.0, self.tile.1)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct World {
    pub tick: Tick,
    pub seed: u64,
    pub map: Map,
    pub factions: BTreeMap<FactionId, Faction>,
    pub units: BTreeMap<EntityId, Unit>,
    pub buildings: BTreeMap<EntityId, Building>,
    pub nodes: BTreeMap<EntityId, ResourceNode>,
    pub vision: BTreeMap<FactionId, VisionGrid>,
    pub winner: Option<FactionId>,
    next_id: u32,
    research: BTreeMap<EntityId, VecDeque<ResearchJob>>,
    allegiance_complete: BTreeSet<FactionId>,
    construction: BTreeMap<EntityId, ConstructionSite>,
    rare_sites: BTreeMap<EntityId, RareSite>,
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
        let mut rng = Rng::from_seed(seed);
        let mut next_id = 1u32;
        let (map, generated_nodes) =
            Map::generate_skirmish(DEFAULT_MAP_SIZE, DEFAULT_MAP_SIZE, &mut rng, &mut next_id);

        let mut world = Self {
            tick: Tick(0),
            seed,
            map,
            factions: BTreeMap::new(),
            units: BTreeMap::new(),
            buildings: BTreeMap::new(),
            nodes: generated_nodes.into_iter().map(|n| (n.id, n)).collect(),
            vision: BTreeMap::new(),
            winner: None,
            next_id,
            research: BTreeMap::new(),
            allegiance_complete: BTreeSet::new(),
            construction: BTreeMap::new(),
            rare_sites: BTreeMap::new(),
            city_statuses: BTreeMap::new(),
            capitals: BTreeMap::new(),
            sieges: BTreeMap::new(),
            garrisons: BTreeMap::new(),
            income: BTreeMap::new(),
        };

        let starts = starting_positions(DEFAULT_MAP_SIZE, entrants.len());
        for (index, (&(name, nation), &start)) in entrants.iter().zip(&starts).enumerate() {
            let faction_id = FactionId(index as u8);
            world.factions.insert(
                faction_id,
                Faction {
                    id: faction_id,
                    name: name.to_owned(),
                    nation,
                    age: Age::Ancient,
                    resources: Resources::starting(),
                    tech: TechLevels::default(),
                    defeated: false,
                },
            );
            world.vision.insert(
                faction_id,
                VisionGrid::new(world.map.width, world.map.height),
            );
            world.spawn_starting_base(faction_id, start, nation);
        }
        world.seed_rares(&starts, &mut rng);
        world.recompute_borders();
        world.recompute_vision();
        world
    }

    fn alloc_id(&mut self) -> EntityId {
        let id = EntityId(self.next_id);
        self.next_id += 1;
        id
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
            (ResourceKind::Timber, (city_tile.0 + 4, city_tile.1 - 3)),
            (ResourceKind::Metal, (city_tile.0 - 4, city_tile.1 - 3)),
            (ResourceKind::Food, (city_tile.0 + 3, city_tile.1 + 4)),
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
                        remaining: 800,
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
            tile,
            hp: kind.spec().max_hp,
            queue: VecDeque::new(),
            defense_cooldown: 0,
            rally_point: None,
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
                hp: kind.spec().max_hp,
                cooldown: 0,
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
                let wonder_pop = b.wonder.map_or(0, |w| w.spec().pop_cap_bonus);
                b.kind.spec().pop_cap + wonder_pop
            })
            .sum();
        let bonus = self
            .factions
            .get(&owner)
            .map_or(0, |f| f.tech.pop_cap_bonus());
        base + bonus
    }

    pub fn step(&mut self, commands: &[(FactionId, Command)]) {
        if self.winner.is_some() {
            return;
        }
        self.tick = self.tick.next();
        for (faction, cmd) in commands {
            self.apply_command(*faction, cmd);
        }
        self.step_economy();
        self.step_training();
        self.step_units();
        self.step_watchtowers();
        self.step_attrition();
        self.cleanup_destroyed();
        self.step_captures();
        self.step_rare_income();
        self.step_construction();
        self.step_research();
        if self.tick.0.is_multiple_of(4) {
            self.recompute_vision();
        }
        self.update_victory();
    }

    pub fn visibility_at(&self, viewer: FactionId, tx: i32, ty: i32) -> Visibility {
        self.vision
            .get(&viewer)
            .map_or(Visibility::Unexplored, |g| g.at(tx, ty))
    }

    pub fn recompute_vision(&mut self) {
        for grid in self.vision.values_mut() {
            grid.decay_to_explored();
        }
        for building in self.buildings.values() {
            if !self.city_usable(building.id) {
                continue;
            }
            if let Some(grid) = self.vision.get_mut(&building.owner) {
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
            let bonus = self
                .factions
                .get(&unit.owner)
                .map_or(0, |f| f.tech.vision_bonus());
            if let Some(grid) = self.vision.get_mut(&unit.owner) {
                grid.reveal_circle(&self.map, tx, ty, unit.kind.spec().vision_radius + bonus);
            }
        }
    }

    fn apply_command(&mut self, actor: FactionId, cmd: &Command) {
        if self.factions.get(&actor).is_none_or(|f| f.defeated) {
            return;
        }
        self.dispatch_command(actor, cmd);
    }

    fn dispatch_command(&mut self, actor: FactionId, cmd: &Command) {
        match cmd {
            Command::Move { units, target } => self.order_move(actor, units, *target),
            Command::Attack { units, target } => self.order_attack(actor, units, *target),
            Command::AttackMove { units, target } => self.order_attack_move(actor, units, *target),
            Command::Gather { units, node } => self.order_gather(actor, units, *node),
            Command::Train { building, kind } => self.try_train(actor, *building, *kind),
            Command::Build { kind, tile } => self.try_build(actor, *kind, *tile),
            Command::BuildWonder { kind, tile } => self.try_build_wonder(actor, *kind, *tile),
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

    fn set_rally(&mut self, actor: FactionId, building_id: EntityId, target: Vec2) {
        if !self.city_usable(building_id) {
            return;
        }
        let clamped = self.clamp_pos(target);
        if let Some(b) = self.buildings.get_mut(&building_id)
            && b.owner == actor
        {
            b.rally_point = Some(clamped);
        }
    }

    fn try_build_wonder(&mut self, actor: FactionId, kind: WonderKind, tile: (i32, i32)) {
        let already_built = self.buildings.values().any(|b| b.wonder == Some(kind));
        if already_built || !self.can_place_building(actor, BuildingKind::Wonder, tile) {
            return;
        }
        let spec = kind.spec();
        let eligible = self
            .factions
            .get(&actor)
            .is_some_and(|f| f.age >= spec.min_age && f.resources.can_afford(spec.cost));
        if !eligible {
            return;
        }
        if let Some(faction) = self.factions.get_mut(&actor)
            && faction.resources.spend(spec.cost)
        {
            let id = self.spawn_building(actor, BuildingKind::Wonder, tile);
            if let Some(b) = self.buildings.get_mut(&id) {
                b.wonder = Some(kind);
            }
            self.recompute_borders();
            self.recompute_vision();
        }
    }

    fn order_attack(&mut self, actor: FactionId, units: &[EntityId], target: EntityId) {
        for id in units {
            if let Some(u) = self.units.get_mut(id)
                && u.owner == actor
            {
                u.order = Order::Attack(target);
            }
        }
    }

    fn order_gather(&mut self, actor: FactionId, units: &[EntityId], node: EntityId) {
        if !self.nodes.contains_key(&node) {
            return;
        }
        for id in units {
            if let Some(u) = self.units.get_mut(id)
                && u.owner == actor
                && u.kind == UnitKind::Citizen
            {
                u.order = Order::Gather(node);
            }
        }
    }

    fn order_work(&mut self, actor: FactionId, units: &[EntityId], target: EntityId) {
        let Some(building) = self.buildings.get(&target).filter(|b| b.owner == actor) else {
            return;
        };
        let capacity = match building.kind.worker_resource() {
            Some(ResourceKind::Food) => 1,
            Some(ResourceKind::Timber) => {
                let (x, y) = building.tile;
                (y - 1..=y + 1)
                    .flat_map(|ty| (x - 1..=x + 1).map(move |tx| (tx, ty)))
                    .filter(|&(tx, ty)| self.map.terrain_at(tx, ty) == Terrain::Forest)
                    .count()
            }
            _ => return,
        };
        let order = Order::Work(target);
        let occupied = self
            .units
            .values()
            .filter(|unit| unit.order == order)
            .count();
        let mut openings = capacity.saturating_sub(occupied);
        for id in units {
            if openings == 0 {
                break;
            }
            if let Some(unit) = self.units.get_mut(id)
                && unit.owner == actor
                && unit.kind == UnitKind::Citizen
                && unit.order != order
            {
                unit.order = order;
                openings -= 1;
            }
        }
    }

    fn unit_commitments(&self, owner: FactionId, kind: UnitKind) -> usize {
        self.committed_unit_kinds(owner)
            .filter(|&entry| entry == kind)
            .count()
    }

    fn committed_unit_kinds(&self, owner: FactionId) -> impl Iterator<Item = UnitKind> {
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
        living.chain(queued).chain(sheltered)
    }

    fn try_train(&mut self, actor: FactionId, building_id: EntityId, kind: UnitKind) {
        let can_train = self.buildings.get(&building_id).is_some_and(|b| {
            b.owner == actor
                && self.city_usable(b.id)
                && b.kind.military_requirement().is_none_or(|(age, military)| {
                    self.factions
                        .get(&actor)
                        .is_some_and(|f| f.age >= age && f.tech.military >= military)
                })
                && b.kind.can_train(kind)
                && b.queue.len() < 5
        });
        if !can_train {
            return;
        }
        if kind == UnitKind::Caravan && !self.can_train_caravan(actor) {
            return;
        }
        let spec = kind.spec();
        if self.population_used(actor) + spec.pop_cost > self.population_cap(actor) {
            return;
        }
        let mut price = spec.cost;
        if kind == UnitKind::Merchant {
            let extra = 10 * self.unit_commitments(actor, kind) as i32;
            price.timber += extra;
            price.wealth += extra;
        }
        if let Some(faction) = self.factions.get_mut(&actor)
            && faction.resources.spend(price)
        {
            let ticks = ((i32::from(spec.train_ticks) * faction.nation.spec().train_time_pct) / 100)
                .max(10) as u16;
            if let Some(building) = self.buildings.get_mut(&building_id) {
                building.queue.push_back(TrainOrder {
                    kind,
                    ticks_left: ticks,
                });
            }
        }
    }

    fn try_build(&mut self, actor: FactionId, kind: BuildingKind, tile: (i32, i32)) {
        if kind.requires_builder() || !self.can_place_building(actor, kind, tile) {
            return;
        }
        let cost = kind.spec().cost;
        if let Some(faction) = self.factions.get_mut(&actor)
            && faction.resources.spend(cost)
        {
            self.spawn_building(actor, kind, tile);
            if kind.spec().border_radius > 0 {
                self.recompute_borders();
            }
        }
    }

    pub fn can_place_building(
        &self,
        actor: FactionId,
        kind: BuildingKind,
        tile: (i32, i32),
    ) -> bool {
        if kind.military_requirement().is_some_and(|(age, military)| {
            self.factions
                .get(&actor)
                .is_none_or(|f| f.age < age || f.tech.military < military)
        }) {
            return false;
        }
        if !self.map.is_passable(tile.0, tile.1)
            || self.map.owner_at(tile.0, tile.1) != Some(actor)
            || self.rare_occupies(tile)
        {
            return false;
        }
        if self
            .buildings
            .values()
            .map(|b| b.tile)
            .chain(self.construction_tiles())
            .any(|(x, y)| {
                let dx = (x - tile.0).abs();
                let dy = (y - tile.1).abs();
                dx < 2 && dy < 2
            })
        {
            return false;
        }
        match kind {
            BuildingKind::City => self.can_found_city(actor, tile),
            BuildingKind::Market => self.can_build_market(actor, tile),
            BuildingKind::Farm
            | BuildingKind::Woodcutter
            | BuildingKind::Mine
            | BuildingKind::Barracks
            | BuildingKind::Library
            | BuildingKind::Wonder
            | BuildingKind::Watchtower
            | BuildingKind::Stable
            | BuildingKind::SiegeFactory => true,
        }
    }

    fn step_economy(&mut self) {
        if !self.tick.0.is_multiple_of(ECONOMY_INTERVAL) {
            return;
        }
        for building in self.buildings.values() {
            if !self.city_usable(building.id) {
                continue;
            }
            let Some(faction) = self.factions.get_mut(&building.owner) else {
                continue;
            };
            if building.kind == BuildingKind::City {
                credit_opening_income(faction, &mut self.income, ResourceKind::Food, self.tick);
                credit_opening_income(faction, &mut self.income, ResourceKind::Timber, self.tick);
            }
            if building.kind == BuildingKind::Market {
                credit_income(
                    faction,
                    &mut self.income,
                    ResourceKind::Wealth,
                    rate_amount(trade::MARKET_WEALTH_RATE, self.tick),
                    self.tick,
                );
            }
            if let Some((kind, amount)) = building.kind.spec().passive_yield {
                let tech_scaled = (amount * faction.tech.economy_percent()) / 100;
                let nation_scaled = (tech_scaled * faction.nation.resource_yield_pct(kind)) / 100;
                credit_income(
                    faction,
                    &mut self.income,
                    kind,
                    nation_scaled.max(1),
                    self.tick,
                );
            }
        }
    }

    fn step_training(&mut self) {
        let mut spawned = Vec::new();
        for building in self.buildings.values_mut() {
            if let Some(front) = building.queue.front_mut() {
                front.ticks_left = front.ticks_left.saturating_sub(1);
                if front.ticks_left == 0 {
                    let done = building.queue.pop_front();
                    if let Some(order) = done {
                        let spawn_pos = Vec2::from_tile(building.tile.0 + 2, building.tile.1);
                        spawned.push((building.owner, order.kind, spawn_pos, building.rally_point));
                    }
                }
            }
        }
        for (owner, kind, pos, rally) in spawned {
            let clamped = self.clamp_pos(pos);
            let id = self.spawn_unit(owner, kind, clamped);
            if let (Some(target), Some(unit)) = (rally, self.units.get_mut(&id)) {
                unit.order = Order::MoveTo(target);
            }
        }
    }

    fn step_units(&mut self) {
        let ids: Vec<EntityId> = self.units.keys().copied().collect();
        for id in ids {
            self.step_single_unit(id);
        }
    }

    fn step_single_unit(&mut self, id: EntityId) {
        let Some(unit) = self.units.get_mut(&id) else {
            return;
        };
        if unit.hp <= 0 || self.factions.get(&unit.owner).is_none_or(|f| f.defeated) {
            return;
        }
        unit.cooldown = unit.cooldown.saturating_sub(1);
        let unit = unit.clone();
        let next_cooldown = unit.cooldown;
        match unit.order {
            Order::Idle
                if unit.kind == UnitKind::Caravan
                    && self.tick.0.is_multiple_of(ECONOMY_INTERVAL) =>
            {
                self.start_trade(&unit)
            }
            Order::Idle => self.step_idle_aggro(id, &unit),
            Order::MoveTo(target) => self.step_move(&unit, target),
            Order::Gather(node_id) => self.step_gather(id, &unit, node_id, next_cooldown),
            Order::Attack(target_id) => self.step_attack(id, &unit, target_id, next_cooldown),
            Order::AttackMove {
                destination,
                target,
            } => self.step_attack_move(&unit, destination, target, next_cooldown),
            Order::Work(building) => self.step_work(&unit, building),
            Order::Garrison { city, resume } => self.step_garrison(&unit, city, resume),
            Order::Construct
            | Order::DeployMerchant {
                deployment: MerchantDeployment::Trading,
                ..
            } => {}
            Order::Trade(route) => self.step_trade(&unit, route),
            Order::DeployMerchant { site, deployment } => {
                self.step_merchant(&unit, site, deployment)
            }
        }
    }

    fn step_move(&mut self, unit: &Unit, destination: Vec2) {
        let next = unit
            .pos
            .step_toward(destination, self.effective_speed(unit));
        if let Some(u) = self.units.get_mut(&unit.id) {
            u.pos = next;
            if next == destination {
                u.order = Order::Idle;
            }
        }
    }

    fn step_work(&mut self, worker: &Unit, target: EntityId) {
        let workplace = self
            .buildings
            .get(&target)
            .filter(|building| building.owner == worker.owner)
            .and_then(|building| Some((building.center(), building.kind.worker_resource()?)));
        let Some((pos, resource)) = workplace else {
            if let Some(unit) = self.units.get_mut(&worker.id) {
                unit.order = Order::Idle;
            }
            return;
        };
        if worker.pos.distance_sq(pos) > i64::from(FIXED_SCALE).pow(2) {
            let next = worker.pos.step_toward(pos, self.effective_speed(worker));
            if let Some(unit) = self.units.get_mut(&worker.id) {
                unit.pos = next;
            }
        } else if self.tick.0.is_multiple_of(ECONOMY_INTERVAL)
            && let Some(faction) = self.factions.get_mut(&worker.owner)
        {
            credit_opening_income(faction, &mut self.income, resource, self.tick);
        }
    }

    fn effective_speed(&self, unit: &Unit) -> i32 {
        let base = unit.kind.spec().speed_per_tick;
        let pct = self
            .factions
            .get(&unit.owner)
            .map_or(100, |f| f.nation.spec().speed_pct);
        ((base * pct) / 100).max(1)
    }

    fn step_idle_aggro(&mut self, id: EntityId, unit: &Unit) {
        if !unit.kind.is_combatant() || !self.tick.0.is_multiple_of(4) {
            return;
        }
        let target = self
            .units
            .values()
            .filter(|other| {
                other.owner != unit.owner && unit.pos.distance(other.pos) <= AGGRO_RANGE
            })
            .min_by_key(|other| unit.pos.distance_sq(other.pos))
            .map(|other| other.id);
        if let (Some(enemy_id), Some(u)) = (target, self.units.get_mut(&id)) {
            u.order = Order::Attack(enemy_id);
        }
    }

    fn step_gather(&mut self, id: EntityId, unit: &Unit, node_id: EntityId, cooldown: u16) {
        let Some(node) = self.nodes.get(&node_id).cloned() else {
            if let Some(u) = self.units.get_mut(&id) {
                u.order = Order::Idle;
            }
            return;
        };
        if unit.pos.distance(node.pos) > GATHER_RANGE {
            let next_pos = unit
                .pos
                .step_toward(node.pos, unit.kind.spec().speed_per_tick);
            if let Some(u) = self.units.get_mut(&id) {
                u.pos = next_pos;
            }
            return;
        }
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
        cooldown: u16,
    ) {
        let eligible = |owner: FactionId, hp: i32, pos: Vec2| {
            let (x, y) = pos.to_tile();
            owner != unit.owner
                && hp > 0
                && unit.pos.distance(pos) <= AGGRO_RANGE
                && self.visibility_at(unit.owner, x, y) == Visibility::Visible
                && (unit.pos.distance(pos) <= unit.kind.spec().range
                    || pos.distance_sq(destination) < unit.pos.distance_sq(destination))
        };
        let retained = current_target.and_then(|id| {
            self.units
                .get(&id)
                .map(|u| (u.owner, u.hp, u.pos))
                .or_else(|| self.buildings.get(&id).map(|b| (b.owner, b.hp, b.center())))
                .filter(|&(owner, hp, pos)| eligible(owner, hp, pos))
                .map(|_| id)
        });
        let target = if self.tick.0.is_multiple_of(4) {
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
        };
        if let Some(u) = self.units.get_mut(&unit.id) {
            u.order = Order::AttackMove {
                destination,
                target,
            };
        }
        if let Some(target) = target {
            self.step_attack(unit.id, unit, target, cooldown);
        } else {
            self.step_move(unit, destination);
        }
    }

    fn step_attack(&mut self, id: EntityId, unit: &Unit, target_id: EntityId, cooldown: u16) {
        if let Some(center) = self.infantry_capture_target(unit, target_id) {
            if !in_capture_range(center, unit.pos) {
                self.step_move(unit, center);
            } else if let Some(u) = self.units.get_mut(&id) {
                u.order = Order::Idle;
            }
            return;
        }
        let target_pos = self
            .units
            .get(&target_id)
            .filter(|target| target.owner != unit.owner && target.hp > 0)
            .map(|target| target.pos)
            .or_else(|| {
                self.buildings
                    .get(&target_id)
                    .filter(|target| target.owner != unit.owner && target.hp > 0)
                    .map(Building::center)
            });
        let Some(target_pos) = target_pos else {
            if let Some(u) = self.units.get_mut(&id) {
                u.order = Order::Idle;
            }
            return;
        };
        let spec = unit.kind.spec();
        if spec.attack <= 0 {
            if let Some(u) = self.units.get_mut(&id) {
                u.order = Order::Idle;
            }
            return;
        }
        if unit.pos.distance(target_pos) > spec.range {
            self.step_move(unit, target_pos);
            return;
        }
        if cooldown == 0 {
            let damage = self.compute_attack_damage(unit, target_id);
            self.apply_attack_damage(target_id, damage);
            if let Some(u) = self.units.get_mut(&id) {
                u.cooldown = spec.cooldown_ticks;
            }
        }
    }

    fn infantry_capture_target(&self, unit: &Unit, target_id: EntityId) -> Option<Vec2> {
        if !capture::is_capture_infantry(unit.kind) {
            return None;
        }
        let status = self.visible_city_status(unit.owner, target_id)?;
        (status != CityStatus::Secure).then(|| self.buildings[&target_id].center())
    }

    fn compute_attack_damage(&self, attacker: &Unit, target_id: EntityId) -> i32 {
        let base = attacker.kind.spec().attack;
        let (tech_pct, nation_pct, age_pct) =
            self.factions
                .get(&attacker.owner)
                .map_or((100, 100, 100), |f| {
                    (
                        f.tech.attack_percent(),
                        f.nation.spec().attack_pct,
                        f.age.combat_percent(),
                    )
                });
        let target_pct = if let Some(target_unit) = self.units.get(&target_id) {
            attacker.kind.counter_percent(target_unit.kind)
        } else {
            attacker.kind.spec().building_damage_pct
        };
        let scaled = (i64::from(base)
            * i64::from(tech_pct)
            * i64::from(nation_pct)
            * i64::from(age_pct)
            * i64::from(target_pct))
            / 100_000_000;
        (scaled as i32).max(1)
    }

    fn apply_attack_damage(&mut self, target_id: EntityId, damage: i32) {
        if let Some(target_unit) = self.units.get_mut(&target_id) {
            target_unit.hp -= damage;
            return;
        }
        let breached = if let Some(target_building) = self.buildings.get_mut(&target_id) {
            target_building.hp -= damage;
            target_building.kind == BuildingKind::City && target_building.hp <= 0
        } else {
            false
        };
        if breached {
            self.breach_city(target_id);
        }
    }

    fn cleanup_destroyed(&mut self) {
        self.units.retain(|_, u| u.hp > 0);
        let prev_buildings = self.buildings.len();
        self.buildings
            .retain(|_, b| b.hp > 0 || b.kind == BuildingKind::City);
        self.nodes.retain(|_, n| n.remaining > 0);
        if self.buildings.len() != prev_buildings {
            self.recompute_borders();
        }
    }

    fn update_victory(&mut self) {
        let mut newly_defeated = Vec::new();
        for (&fid, faction) in &mut self.factions {
            let has_city = self
                .buildings
                .values()
                .any(|b| b.owner == fid && b.kind == BuildingKind::City);
            if !faction.defeated
                && !has_city
                && !self.sieges.values().any(|siege| siege.defender == fid)
            {
                faction.defeated = true;
                newly_defeated.push(fid);
            }
        }
        for owner in newly_defeated {
            self.remove_faction_garrisons(owner);
        }
        let alive: Vec<FactionId> = self
            .factions
            .values()
            .filter(|f| !f.defeated)
            .map(|f| f.id)
            .collect();
        if self.factions.len() > 1 && alive.len() == 1 {
            self.winner = Some(alive[0]);
            return;
        }
        if let Some(&fid) = self
            .factions
            .iter()
            .find(|&(&id, faction)| {
                !faction.defeated && self.wonder_points(id) >= WONDER_VICTORY_POINTS
            })
            .map(|(id, _)| id)
        {
            self.winner = Some(fid);
        }
    }

    pub fn recompute_borders(&mut self) {
        self.map.owners.fill(None);
        let emitters: Vec<_> = self
            .buildings
            .values()
            .filter(|b| b.kind.spec().border_radius > 0)
            .map(|b| {
                let bonus = self
                    .factions
                    .get(&b.owner)
                    .map_or(0, |f| f.tech.border_bonus() + f.nation.spec().border_bonus);
                (
                    self.city_usable(b.id).then_some(b.owner),
                    b.tile,
                    b.kind.spec().border_radius + bonus,
                )
            })
            .collect();

        for y in 0..self.map.height {
            for x in 0..self.map.width {
                if self.map.terrain_at(x, y) == Terrain::Water {
                    continue;
                }
                if let (Some(owner), Some(idx)) =
                    (nearest_border_owner(x, y, &emitters), self.map.index(x, y))
                {
                    self.map.owners[idx] = Some(owner);
                }
            }
        }
    }

    fn clamp_pos(&self, pos: Vec2) -> Vec2 {
        let max_x = (self.map.width - 2) * FIXED_SCALE;
        let max_y = (self.map.height - 2) * FIXED_SCALE;
        Vec2::new(
            pos.x.clamp(FIXED_SCALE, max_x),
            pos.y.clamp(FIXED_SCALE, max_y),
        )
    }

    pub fn checksum(&self) -> [u8; 32] {
        #[expect(clippy::expect_used, reason = "derived Serialize on World cannot fail")]
        let bytes = postcard::to_allocvec(self).expect("World serialization cannot fail");
        *blake3::hash(&bytes).as_bytes()
    }
}

fn nearest_border_owner(
    x: i32,
    y: i32,
    emitters: &[(Option<FactionId>, (i32, i32), i32)],
) -> Option<FactionId> {
    emitters
        .iter()
        .filter_map(|&(owner, (bx, by), radius)| {
            let dx = x - bx;
            let dy = y - by;
            let dist_sq = dx * dx + dy * dy;
            (dist_sq <= radius * radius).then_some((owner, dist_sq))
        })
        .min_by_key(|&(_, dist_sq)| dist_sq)
        .and_then(|(owner, _)| owner)
}

fn credit_opening_income(
    faction: &mut Faction,
    ledgers: &mut BTreeMap<FactionId, [IncomeLedger; 6]>,
    kind: ResourceKind,
    tick: Tick,
) {
    let rate = OPENING_INCOME_RATE * faction.tech.economy_percent() / 100;
    let rate = rate * faction.nation.resource_yield_pct(kind) / 100;
    credit_income(faction, ledgers, kind, rate_amount(rate, tick), tick);
}

fn rate_amount(rate: i32, tick: Tick) -> i32 {
    let second = ((tick.0 / ECONOMY_INTERVAL - 1) % OPENING_INCOME_PERIOD as u64) as i32;
    rate * (second + 1) / OPENING_INCOME_PERIOD - rate * second / OPENING_INCOME_PERIOD
}

fn starting_positions(map_size: i32, count: usize) -> Vec<(i32, i32)> {
    let margin = 8;
    let far = map_size - margin - 1;
    let mid = map_size / 2;
    let slots = [
        (margin, margin),
        (far, far),
        (far, margin),
        (margin, far),
        (mid, margin),
        (mid, far),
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
        world.step_single_unit(attacker);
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
        world.step_single_unit(attacker);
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
        world.step_single_unit(attacker);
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
        world.step_single_unit(attacker);
        assert_eq!(
            world.units[&attacker].order,
            Order::AttackMove {
                destination,
                target: None
            }
        );
        world.recompute_vision();
        world.step_single_unit(attacker);
        assert_eq!(
            world.units[&attacker].order,
            Order::AttackMove {
                destination,
                target: Some(enemy)
            }
        );
        world.vision.get_mut(&owner).unwrap().decay_to_explored();
        world.step_single_unit(attacker);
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
        world.step_single_unit(attacker);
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
        world.step_single_unit(attacker);
        assert_eq!(world.city_status(city), Some(CityStatus::Breached));
        let breached_hp = world.buildings[&city].hp;
        world.step_single_unit(second);
        world.step_single_unit(attacker);
        world.step_single_unit(focused);
        assert_eq!(world.units[&focused].order, Order::Idle);
        assert_eq!(world.buildings[&city].hp, breached_hp);
    }
}
