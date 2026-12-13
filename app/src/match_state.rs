mod alerts;
pub(crate) mod aviation;
pub(crate) mod diplomacy;
mod maneuvers;
pub(crate) use maneuvers::{MarchInput, MarchSettings};
mod bulletins;
pub(crate) use bulletins::{Bulletin, Milestone};
mod catalog;
mod contest;
mod crews;
mod gestures;
mod production;
pub(crate) mod queues;
pub(crate) mod wonders;
pub(crate) use production::{Production, ProductionAction};
mod orders;
pub(crate) use orders::{Assignment, FieldOrder};
mod inspection;
mod landmarks;
pub(crate) mod ledger;
mod matchup;
pub(crate) use gestures::ClickKind;
use inspection::MapCursor;
pub(crate) use inspection::{Inspection, Pointer, requirement as building_requirement};
pub(crate) mod requests;
pub(crate) mod routes;
mod sites;
mod standings;
mod strategy;
pub(crate) use standings::{Affiliation, MatchReport, NationRecord, Standings};
mod checkpoint;
pub(crate) mod recording;
pub(crate) use catalog::shortfall;
use catalog::{Catalog, Selection};
pub(crate) use checkpoint::{SaveSlot, Voyage};
use recording::Recording;
use rise_core::ManagementOrder;
use std::collections::VecDeque;

use crate::skirmish::SoloSetup;
use rise_core::sim::{
    AllegianceStatus, AttritionState, CITY_ECONOMIC_RADIUS, CityStatus, Council, CouncilBlock,
    DistrictSite, GarrisonStatus, Improvement, IncomeReading, Seat,
};
use rise_core::{
    Age, BuildingKind, Command, EntityId, FIXED_SCALE, FactionId, MerchantDeployment, RareKind,
    RareSite, ResearchProject, Resources, ShelterOrder, TICKS_PER_SECOND, TechLevels, UnitKind,
    WonderKind, World, ai,
};
#[cfg(test)]
use rise_core::{Nation, Order};
use rise_net::{Lobby, SeatKind, TICKS_PER_TURN, TurnBatch};
use rise_render::{IsoCamera, MapMode, SelectRect, presentation::countdown, sites::SiteLabels};
#[cfg(target_arch = "wasm32")]
use rise_render::{Placement, PlacementGhost, RenderOverlay};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BuildChoice {
    Building(BuildingKind),
    Wonder(WonderKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QuickSelect {
    Entity(EntityId),
    Unit(UnitKind),
    Building(BuildingKind),
    Army,
    Fleet,
    IdleCitizen,
    Military,
}

impl BuildChoice {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Building(kind) => kind.spec().label,
            Self::Wonder(kind) => kind.spec().label,
        }
    }

    pub(crate) const fn building_kind(self) -> BuildingKind {
        match self {
            Self::Building(kind) => kind,
            Self::Wonder(_) => BuildingKind::Wonder,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CombatControls {
    Unavailable,
    Ready,
    Targeting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CommandMode {
    Target(Assignment),
    Flight(rise_core::sim::AirService),
    Select,
    Attack,
    Waypoint,
    Garrison,
    Rally,
    Place(BuildChoice),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AttritionCounts {
    pub(crate) exposed: usize,
    pub(crate) supplied: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TowerResearch {
    pub(crate) tower: EntityId,
    pub(crate) allegiance: AllegianceStatus,
    pub(crate) cost: Resources,
    pub(crate) damage: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HudState {
    pub(crate) sound: rise_render::battle::Soundscape,
    pub(crate) bulletins: Vec<Bulletin>,
    pub(crate) catalog: Catalog,
    pub(crate) map: MapMode,
    pub(crate) shipping: Option<routes::Shipping>,
    pub(crate) labels: SiteLabels,
    pub(crate) standings: Standings,
    pub(crate) selection: Selection,
    pub(crate) resources: Resources,
    pub(crate) income: [IncomeReading; 6],
    pub(crate) age: Age,
    pub(crate) tech: TechLevels,
    pub(crate) council: Council,
    pub(crate) seat_blocks: [Option<CouncilBlock>; 2],
    pub(crate) research: Vec<(ResearchProject, Option<u32>)>,
    pub(crate) tower_research: Option<TowerResearch>,
    pub(crate) cities: (usize, usize),
    pub(crate) city_notice: Option<String>,
    pub(crate) district: Option<String>,
    pub(crate) capital_notices: Vec<String>,
    pub(crate) jobs: Vec<queues::Job>,
    pub(crate) hovered_rare: Option<RareKind>,
    pub(crate) inspection: Option<Inspection>,
    pub(crate) connected_rares: Vec<RareKind>,
    pub(crate) wonder_points: u16,
    pub(crate) pop_used: u16,
    pub(crate) pop_cap: u16,
    pub(crate) tick: u64,
    pub(crate) selected_count: usize,
    pub(crate) attrition: AttritionCounts,
    pub(crate) group_sizes: [usize; 10],
    pub(crate) combat: CombatControls,
    pub(crate) march: MarchSettings,
    pub(crate) can_build: bool,
    pub(crate) garrison: Option<GarrisonStatus>,
    pub(crate) local_workers: usize,
    pub(crate) idle_citizens: usize,
    pub(crate) selected_label: String,
    pub(crate) selected_building: Option<BuildingKind>,
    pub(crate) production: Option<(UnitKind, u16, usize)>,
    pub(crate) command_mode: CommandMode,
    pub(crate) winner: Option<String>,
    pub(crate) player_won: bool,
}

impl HudState {
    pub(crate) const fn architecture(&self) -> rise_render::art::Architecture {
        rise_render::art::Architecture::new(self.selection.nation, self.age)
    }
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            standings: Standings::default(),
            bulletins: Vec::new(),
            sound: rise_render::battle::Soundscape::default(),
            catalog: Catalog::default(),
            map: MapMode::Inset,
            shipping: None,
            labels: SiteLabels::Hidden,
            selection: Selection::default(),
            resources: Resources::starting(),
            income: [IncomeReading::default(); 6],
            age: Age::Ancient,
            tech: TechLevels::default(),
            council: Council::default(),
            seat_blocks: [Some(CouncilBlock::Locked); 2],
            research: Vec::new(),
            tower_research: None,
            cities: (0, 0),
            city_notice: None,
            district: None,
            capital_notices: Vec::new(),
            jobs: Vec::new(),
            hovered_rare: None,
            inspection: None,
            connected_rares: Vec::new(),
            wonder_points: 0,
            pop_used: 0,
            pop_cap: 0,
            tick: 0,
            selected_count: 0,
            attrition: AttritionCounts::default(),
            group_sizes: [0; 10],
            combat: CombatControls::Unavailable,
            march: MarchSettings::default(),
            can_build: false,
            garrison: None,
            local_workers: 0,
            idle_citizens: 0,
            selected_label: "None".into(),
            selected_building: None,
            production: None,
            command_mode: CommandMode::Select,
            winner: None,
            player_won: false,
        }
    }
}

pub(crate) struct MatchState {
    pub(crate) world: World,
    pub(crate) expedition: Option<rise_core::crown::Expedition>,
    pub(crate) local_faction: FactionId,
    pub(crate) ai_factions: Vec<FactionId>,
    pub(crate) camera: IsoCamera,
    pub(crate) labels: SiteLabels,
    bulletins: VecDeque<Bulletin>,
    history: std::rc::Rc<rise_render::history::History>,
    recording: Option<Box<Recording>>,
    pub(crate) battle: rise_render::battle::BattleView,
    pub(crate) difficulty: ai::Difficulty,
    pub(crate) selected: Vec<EntityId>,
    groups: [Vec<EntityId>; 10],
    pub(crate) pending_commands: Vec<Command>,
    pub(crate) committed_turns: VecDeque<TurnBatch>,
    pub(crate) sub_tick: u64,
    next_submit_turn: u64,
    command_mode: CommandMode,
    cursor: MapCursor,
    pub(crate) select_rect: Option<SelectRect>,
    formation: rise_core::sim::Formation,
    pub(crate) preview_march: Option<rise_core::sim::March>,
}

fn home_city(world: &World, owner: FactionId) -> Option<&rise_core::Building> {
    world
        .buildings
        .values()
        .find(|b| b.owner == owner && b.kind == BuildingKind::City)
}

fn production_status(building: &rise_core::Building) -> Option<(UnitKind, u16, usize)> {
    let front = building.queue.front()?;
    Some((front.kind, front.ticks_left, building.queue.len()))
}

impl MatchState {
    fn site_icon(&self, site: &rise_core::Building) -> rise_render::art::Sprite {
        rise_render::art::Sprite::landmark(
            &self.world.building_report(site),
            self.world.factions[&site.owner].nation,
        )
    }

    pub(crate) fn hud(&self) -> HudState {
        let world = &self.world;
        let owner = self.local_faction;
        let Some(f) = world.factions.get(&owner) else {
            return HudState::default();
        };
        let selected_building = self.selected_building();
        let catalog = self.catalog(f.age);
        let research = world.research_jobs(owner).collect::<Vec<_>>();
        HudState {
            sound: self.battle.soundscape(world, owner, &self.camera),
            bulletins: self.recent_events(),
            jobs: self.jobs(f, &research, &catalog.wonders),
            catalog,
            map: self.camera.map,
            shipping: self.shipping(),
            labels: self.labels,
            selection: self.inspect_selection(),
            resources: f.resources,
            income: world.commerce_income(owner),
            age: f.age,
            tech: f.tech,
            council: f.council,
            seat_blocks: Seat::ALL.map(|seat| world.session_offer(owner, seat).err()),
            research,
            tower_research: self.tower_research(selected_building),
            cities: (world.city_count(owner), world.city_limit(owner)),
            city_notice: self.city_notice(),
            district: self.district_label(),
            standings: self.standings(),
            capital_notices: self.capital_notices(),
            hovered_rare: self.hovered_rare(),
            inspection: self.inspect(),
            connected_rares: self.connected_rare_kinds(),
            wonder_points: world.wonder_points(owner),
            pop_used: world.population_used(owner),
            pop_cap: world.population_cap(owner),
            tick: world.tick.0,
            selected_count: self.selected.len(),
            attrition: self.selected_attrition(),
            group_sizes: std::array::from_fn(|slot| self.groups[slot].len()),
            combat: self.combat_controls(),
            march: self.march_settings(),
            can_build: self.has_selected_citizen(),
            garrison: selected_building.and_then(|b| world.city_garrison(b.id)),
            local_workers: selected_building.map_or(0, |b| world.town_bell_workers(b.id).len()),
            idle_citizens: self.idle_citizen_count(),
            selected_label: self.selection_label(f.age),
            selected_building: self.selected_producer_kind(selected_building),
            production: selected_building.and_then(production_status),
            command_mode: self.command_mode,
            winner: self.winner_name(),
            player_won: world.won(owner),
        }
    }

    fn winner_name(&self) -> Option<String> {
        Some(self.world.factions.get(&self.world.winner?)?.name.clone())
    }

    fn tower_research(&self, selected: Option<&rise_core::Building>) -> Option<TowerResearch> {
        let tower = selected.filter(|b| b.kind == BuildingKind::Watchtower)?.id;
        let owner = self.local_faction;
        let allegiance = self.world.allegiance(owner);
        Some(TowerResearch {
            tower,
            allegiance,
            cost: if allegiance == AllegianceStatus::Available {
                self.world.allegiance_cost(owner)
            } else {
                Resources::default()
            },
            damage: self.world.border_attrition_damage(owner),
        })
    }

    fn selected_attrition(&self) -> AttritionCounts {
        let mut units = self
            .selected
            .iter()
            .filter_map(|id| self.world.units.get(id))
            .peekable();
        let mut counts = AttritionCounts::default();
        if units.peek().is_some() {
            let field = self.world.attrition_field();
            for unit in units {
                match field.status(unit) {
                    AttritionState::Exposed => counts.exposed += 1,
                    AttritionState::Supplied => counts.supplied += 1,
                    AttritionState::Safe => {}
                }
            }
        }
        counts
    }

    fn connected_rare_kinds(&self) -> Vec<RareKind> {
        let mut kinds: Vec<_> = self.world.connected_rares(self.local_faction).collect();
        kinds.sort_unstable();
        kinds.dedup();
        kinds
    }

    fn selected_producer_kind(
        &self,
        building: Option<&rise_core::Building>,
    ) -> Option<BuildingKind> {
        building
            .filter(|b| {
                self.world
                    .city_status(b.id)
                    .is_none_or(|s| s == CityStatus::Secure)
            })
            .map(|b| b.kind)
    }

    fn district_label(&self) -> Option<String> {
        if let CommandMode::Place(choice) = self.command_mode {
            let kind = choice.building_kind();
            if !kind.one_per_city() {
                return None;
            }
            let name = choice.label();
            let radius = CITY_ECONOMIC_RADIUS / FIXED_SCALE;
            let rule = format!("One {name} per city within {radius} tiles");
            let site = self
                .hover_tile()
                .map(|tile| self.world.district_site(self.local_faction, kind, tile));
            return Some(match site {
                None | Some(DistrictSite::Outside) => format!("{rule} of a secure center"),
                Some(DistrictSite::Reserved(id)) => format!(
                    "{} already has a {name} built or reserved",
                    self.city_label(id)
                ),
                Some(DistrictSite::Available(id)) => {
                    let Some(spec) = Improvement::for_building(kind) else {
                        return Some(format!("{}  ·  {rule}", self.city_label(id)));
                    };
                    let effect = self.world.projected_district(id, kind)?;
                    let output = effect.output;
                    format!(
                        "{}  ·  {} producing  ·  +{}% {} output  ·  {} → {} {} per {}s before cap  ·  {rule}",
                        self.city_label(id),
                        effect.producers,
                        spec.bonus_percent,
                        spec.workplace.spec().label,
                        output.baseline,
                        output.enhanced,
                        output.kind.label(),
                        rise_core::sim::INCOME_SECONDS
                    )
                }
            });
        }
        let effect = self.world.district_effect(self.selected_building()?.id)?;
        let Some(id) = effect.city else {
            return Some("Outside city radius  ·  Base output".into());
        };
        let spec = effect.improvement;
        let status = if effect.active {
            format!("+{}%", spec.bonus_percent)
        } else {
            format!("{} inactive", spec.building.spec().label)
        };
        Some(format!(
            "{}  ·  {} output {status}  ·  {} producing",
            self.city_label(id),
            spec.workplace.spec().label,
            effect.producers
        ))
    }

    fn city_label(&self, id: EntityId) -> String {
        let city = &self.world.buildings[&id];
        let (x, y) = city.tile;
        let label = city
            .city_name
            .map_or_else(|| "City".into(), |name| name.to_string());
        format!("{label} ({x}, {y})")
    }

    fn city_notice(&self) -> Option<String> {
        let hovered = self
            .hover_tile()
            .and_then(|tile| self.visible_city_at(tile));
        let city = hovered.or_else(|| self.selected_building())?;
        let label = if self.world.is_capital(city.id) {
            "Capital"
        } else {
            "City"
        };
        match self
            .world
            .visible_city_status(self.local_faction, city.id)?
        {
            CityStatus::Secure => None,
            CityStatus::Breached => Some(format!(
                "{label} breached: outnumber nearby defenders with infantry present."
            )),
            CityStatus::Occupied {
                occupier,
                remaining_ticks,
            } => Some(format!(
                "{label} occupied by {} | Assimilation in {}",
                self.world.factions.get(&occupier)?.name,
                countdown(remaining_ticks)
            )),
        }
    }

    fn visible_city_at(&self, (x, y): (i32, i32)) -> Option<&rise_core::Building> {
        self.world.buildings.values().find(|city| {
            city.tile == (x, y)
                && self
                    .world
                    .visible_city_status(self.local_faction, city.id)
                    .is_some()
        })
    }

    fn capital_notices(&self) -> Vec<String> {
        self.world
            .capital_sieges()
            .filter_map(|siege| {
                let time = countdown(siege.remaining_ticks);
                if siege.defender == self.local_faction {
                    Some(format!("Retake your capital  ·  Defeat in {time}"))
                } else if siege.occupier == self.local_faction {
                    let name = &self.world.factions.get(&siege.defender)?.name;
                    Some(format!("{name} capital secured  ·  Annex nation in {time}"))
                } else {
                    None
                }
            })
            .collect()
    }

    fn combat_controls(&self) -> CombatControls {
        if self.selected_combatants().next().is_none() {
            CombatControls::Unavailable
        } else if self.command_mode == CommandMode::Attack {
            CombatControls::Targeting
        } else {
            CombatControls::Ready
        }
    }

    fn has_selected_citizen(&self) -> bool {
        self.selected_citizens().next().is_some()
    }

    fn selected_citizens(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.selected.iter().copied().filter(|id| {
            self.world.units.get(id).is_some_and(|unit| {
                unit.owner == self.local_faction && unit.hp > 0 && unit.kind == UnitKind::Citizen
            })
        })
    }

    pub(crate) fn idle_citizen_count(&self) -> usize {
        self.world.idle_citizens(self.local_faction).count()
    }

    fn selected_building(&self) -> Option<&rise_core::Building> {
        self.selected
            .first()
            .and_then(|id| self.world.buildings.get(id))
            .filter(|b| b.owner == self.local_faction)
    }

    fn selection_label(&self, age: Age) -> String {
        if let Some(unit) = self
            .selected
            .first()
            .and_then(|id| self.world.units.get(id))
        {
            return self.unit_label(unit.id, unit.kind, age);
        }
        self.selected_building()
            .map_or("None", |b| {
                b.wonder.map_or(b.kind.spec().label, |w| w.spec().label)
            })
            .to_owned()
    }

    pub(crate) fn online(seed: u64, lobby: &Lobby, local_faction: FactionId) -> Self {
        let ai_factions = lobby
            .seats
            .iter()
            .filter(|s| s.kind == SeatKind::Ai)
            .map(|s| s.faction)
            .collect();
        let mut state = Self::from_world(lobby.world(seed), local_faction, ai_factions);
        state.difficulty = lobby.rules.difficulty;
        state
    }

    #[cfg(test)]
    fn solo(seed: u64, player_name: &str, nation: Nation) -> Self {
        Self::skirmish(seed, player_name, SoloSetup::new(nation))
    }

    pub(crate) fn campaign(chapter: rise_core::sim::Chapter, player_name: &str) -> Self {
        Self::single_player(
            World::new_campaign(chapter, player_name),
            chapter.scenario().difficulty,
            rise_core::sim::CAMPAIGN_PLAYER,
        )
    }

    pub(crate) fn crossing(expedition: rise_core::crown::Expedition, player_name: &str) -> Self {
        let mut game = Self::single_player(
            expedition.world(player_name),
            expedition.origin().difficulty(),
            rise_core::sim::CAMPAIGN_PLAYER,
        );
        game.expedition = Some(expedition);
        game
    }

    fn single_player(world: World, difficulty: ai::Difficulty, owner: FactionId) -> Self {
        let rivals = world
            .factions
            .keys()
            .copied()
            .filter(|&id| id != owner)
            .collect();
        let mut game = Self::from_world(world, owner, rivals);
        game.difficulty = difficulty;
        game
    }

    pub(crate) fn free_play(plan: crate::skirmish::FreePlay, player_name: &str) -> Self {
        Self::single_player(
            plan.start(player_name),
            ai::Difficulty::default(),
            FactionId(0),
        )
    }

    pub(crate) fn skirmish(seed: u64, player_name: &str, setup: SoloSetup) -> Self {
        let world = setup.start(seed, player_name);
        Self::single_player(world, setup.difficulty, setup.player().id())
    }

    fn from_world(world: World, local_faction: FactionId, ai_factions: Vec<FactionId>) -> Self {
        let mut camera = IsoCamera::new(1280.0, 720.0);
        camera.zoom = 2.26;
        if let Some(city) = home_city(&world, local_faction) {
            camera.focus_tile(city.tile.0, city.tile.1);
        }
        Self {
            expedition: None,
            recording: None,
            history: std::rc::Rc::new(rise_render::history::History::new(&world)),
            battle: rise_render::battle::BattleView::for_world(&world, local_faction),
            world,
            local_faction,
            ai_factions,
            difficulty: ai::Difficulty::Veteran,
            camera,
            labels: SiteLabels::Hidden,
            selected: Vec::new(),
            groups: std::array::from_fn(|_| Vec::new()),
            pending_commands: Vec::new(),
            committed_turns: VecDeque::new(),
            sub_tick: 0,
            next_submit_turn: 0,
            command_mode: CommandMode::Select,
            cursor: MapCursor::Hidden,
            bulletins: VecDeque::new(),
            select_rect: None,
            formation: rise_core::sim::Formation::Block,
            preview_march: None,
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn overlay(&self) -> RenderOverlay {
        let placement = match (self.command_mode, self.hover_tile()) {
            (CommandMode::Place(choice), None) => Some(Placement::Choosing(choice.building_kind())),
            (CommandMode::Place(choice), Some(tile)) => Some(Placement::Preview(PlacementGhost {
                kind: choice.building_kind(),
                sprite: match choice {
                    BuildChoice::Wonder(kind) => rise_render::art::Sprite::wonder(kind),
                    BuildChoice::Building(kind) => rise_render::art::Architecture::from(
                        &self.world.factions[&self.local_faction],
                    )
                    .building(kind),
                },
                tile,
                valid: self.placement_commands(choice, tile).is_some(),
            })),
            _ => None,
        };
        RenderOverlay {
            labels: self.visible_labels(),
            viewer: self.local_faction,
            select_rect: self.select_rect,
            march: self.preview_march,
            flight: self.flight_preview(),
            placement,
        }
    }

    pub(crate) fn assign_group(&mut self, slot: usize) {
        let Some(group) = self.groups.get_mut(slot) else {
            return;
        };
        let units: Vec<_> = self
            .selected
            .iter()
            .copied()
            .filter(|id| {
                self.world
                    .units
                    .get(id)
                    .is_some_and(|unit| unit.owner == self.local_faction && unit.hp > 0)
            })
            .collect();
        if !units.is_empty() {
            *group = units;
        }
    }

    pub(crate) fn recall_group(&mut self, slot: usize) {
        self.prune_selection();
        let Some(group) = self.groups.get(slot) else {
            return;
        };
        let ready: Vec<_> = group
            .iter()
            .copied()
            .filter(|id| self.world.units.contains_key(id))
            .collect();
        let Some(first) = ready.first() else { return };
        if self.selected.len() == ready.len() && ready.iter().all(|id| self.selected.contains(id)) {
            let (x, y) = self.world.units[first].pos.to_tile();
            self.camera.focus_tile(x, y);
        } else {
            self.selected = ready;
        }
        self.cancel_mode();
    }

    pub(crate) fn start_attack_targeting(&mut self) {
        if self.selected_combatants().next().is_some() {
            self.command_mode = CommandMode::Attack;
        }
    }

    pub(crate) fn start_garrison_targeting(&mut self) {
        if self.has_selected_citizen() {
            self.command_mode = CommandMode::Garrison;
        }
    }

    pub(crate) fn town_bell(&mut self) {
        if self.ungarrison() {
            return;
        }
        let Some(city) = self.selected_building().map(|b| b.id) else {
            return;
        };
        let units = self.world.town_bell_workers(city);
        if !units.is_empty() {
            self.pending_commands.push(Command::Shelter {
                city,
                order: ShelterOrder::Enter(units),
            });
        }
    }

    fn ungarrison(&mut self) -> bool {
        let Some(city) = self.selected_building().map(|b| b.id).filter(|&city| {
            self.world
                .city_garrison(city)
                .is_some_and(|s| s.sheltering() > 0)
        }) else {
            return false;
        };
        self.pending_commands.push(Command::Shelter {
            city,
            order: ShelterOrder::Release,
        });
        true
    }

    pub(crate) fn cancel_mode(&mut self) {
        self.command_mode = CommandMode::Select;
        self.select_rect = None;
        self.preview_march = None;
    }

    pub(crate) fn start_build(&mut self, choice: BuildChoice) {
        self.command_mode = CommandMode::Place(choice);
    }

    pub(crate) fn handle_hover(&mut self, x: f32, y: f32) {
        self.cursor = MapCursor::Screen(x, y);
    }

    pub(crate) fn clear_hover(&mut self) {
        self.cursor = MapCursor::Hidden;
    }

    fn hovered_point(&self) -> Option<rise_core::Vec2> {
        let (x, y) = self.cursor_point()?;
        if self.camera.map.expanded()
            || self
                .camera
                .minimap_hit_test(x, y, self.world.map.width, self.world.map.height)
                .is_some()
        {
            return None;
        }
        Some(self.camera.screen_to_world(x, y))
    }

    fn hover_tile(&self) -> Option<(i32, i32)> {
        self.hovered_point().map(rise_core::Vec2::to_tile)
    }

    fn hovered_rare(&self) -> Option<RareKind> {
        self.rare_at(self.hovered_point()?).map(|site| site.kind)
    }

    pub(crate) fn refresh_hover(&self, hud: &mut HudState) {
        hud.map = self.camera.map;
        hud.shipping = self.shipping();
        hud.labels = self.labels;
        hud.command_mode = self.command_mode;
        hud.hovered_rare = self.hovered_rare();
        hud.inspection = self.inspect();
        hud.district = self.district_label();
        hud.city_notice = self.city_notice();
    }

    pub(crate) fn quick_select(&mut self, target: QuickSelect) {
        self.camera.map = MapMode::Inset;
        if let QuickSelect::Entity(id) = target {
            self.follow_bulletin(id);
            return;
        }
        if matches!(target, QuickSelect::Army | QuickSelect::Fleet) {
            self.selected = self
                .world
                .units
                .values()
                .filter(|u| {
                    u.owner == self.local_faction
                        && if target == QuickSelect::Fleet {
                            u.kind.is_combatant() && u.kind.is_vessel()
                        } else {
                            u.kind.is_land_combatant()
                        }
                })
                .map(|u| u.id)
                .collect();
            self.cancel_mode();
            return;
        }
        let candidates = || {
            self.world
                .units
                .values()
                .filter_map(|unit| {
                    let matches = match target {
                        QuickSelect::IdleCitizen => unit.is_idle_citizen(),
                        QuickSelect::Unit(kind) => unit.kind == kind,
                        QuickSelect::Military => unit.kind.is_combatant(),
                        QuickSelect::Building(_)
                        | QuickSelect::Entity(_)
                        | QuickSelect::Army
                        | QuickSelect::Fleet => false,
                    };
                    (unit.owner == self.local_faction && matches).then_some((unit.id, unit.pos))
                })
                .chain(self.world.buildings.values().filter_map(|building| {
                    let matches = target == QuickSelect::Building(building.kind);
                    (building.owner == self.local_faction && matches)
                        .then_some((building.id, building.center()))
                }))
        };
        let current = self
            .selected
            .first()
            .copied()
            .filter(|id| candidates().any(|(candidate, _)| candidate == *id));
        let next =
            candidates().min_by_key(|(id, _)| (current.is_some_and(|current| *id <= current), *id));
        if let Some((id, pos)) = next {
            self.select_at(id, pos);
        }
    }

    fn select_at(&mut self, id: EntityId, pos: rise_core::Vec2) {
        self.camera.map = MapMode::Inset;
        self.selected.clear();
        self.selected.push(id);
        let (x, y) = pos.to_tile();
        self.camera.focus_tile(x, y);
        self.cancel_mode();
    }

    pub(crate) fn handle_box_select(&mut self, rect: SelectRect) {
        self.select_rect = None;
        if self.drag_minimap(rect) || self.camera.map.expanded() {
            return;
        }
        self.cancel_mode();
        let mut units: Vec<EntityId> = self
            .world
            .units
            .values()
            .filter(|u| {
                if u.owner != self.local_faction {
                    return false;
                }
                let (sx, sy) = self.camera.world_to_screen(self.battle.feet(u));
                rect.contains(sx, sy)
            })
            .map(|u| u.id)
            .collect();
        if units
            .iter()
            .any(|id| self.world.units[id].kind.is_combatant())
        {
            units.retain(|id| self.world.units[id].kind.is_combatant());
        }
        self.selected = units;
    }

    fn handle_primary_click(&mut self, pos: rise_core::Vec2) {
        match self.command_mode {
            CommandMode::Flight(service) => self.launch(service, pos.to_tile()),
            CommandMode::Target(goal) => self.choose_target(goal, pos),
            CommandMode::Rally => self.set_selected_rally(pos),
            CommandMode::Select => self.select_near(pos),
            CommandMode::Waypoint => self.waypoint(pos),
            CommandMode::Attack => {
                let target = self.find_enemy_target(pos);
                self.issue_attack_order(pos, target);
                self.command_mode = CommandMode::Select;
            }
            CommandMode::Garrison => {
                if let Some(city) = self.owned_building_at(pos, |b| {
                    self.world
                        .city_garrison(b.id)
                        .is_some_and(|s| s.occupied < s.capacity)
                }) {
                    let units = self.selected_citizens().collect();
                    self.pending_commands.push(Command::Shelter {
                        city,
                        order: ShelterOrder::Enter(units),
                    });
                    self.command_mode = CommandMode::Select;
                }
            }
            CommandMode::Place(choice) => {
                if let Some(commands) = self.placement_commands(choice, pos.to_tile()) {
                    self.pending_commands.extend(commands);
                    self.command_mode = CommandMode::Select;
                }
            }
        }
    }

    fn click_minimap(&mut self, x: i32, y: i32) {
        if let CommandMode::Flight(service) = self.command_mode {
            self.launch(service, (x, y));
        } else if self.command_mode == CommandMode::Waypoint {
            self.waypoint(rise_core::Vec2::from_tile(x, y));
        } else if self.command_mode == CommandMode::Rally {
            self.set_selected_rally(rise_core::Vec2::from_tile(x, y));
        } else if self.command_mode == CommandMode::Target(Assignment::Patrol) {
            self.choose_target(Assignment::Patrol, rise_core::Vec2::from_tile(x, y));
        } else if self.command_mode == CommandMode::Attack {
            self.issue_attack_order(rise_core::Vec2::from_tile(x, y), None);
            self.command_mode = CommandMode::Select;
        } else {
            self.camera.focus_tile(x, y);
        }
    }

    fn placement_commands(&self, choice: BuildChoice, tile: (i32, i32)) -> Option<Vec<Command>> {
        if choice.building_kind().requires_builder() {
            self.construction_commands(choice.building_kind(), tile)
        } else {
            self.instant_placement(choice, tile)
                .map(|order| vec![order])
        }
    }

    fn instant_placement(&self, choice: BuildChoice, tile: (i32, i32)) -> Option<Command> {
        let owner = self.local_faction;
        let kind = choice.building_kind();
        if let BuildChoice::Wonder(wonder) = choice {
            return self
                .world
                .can_build_wonder(owner, wonder, tile)
                .then_some(Command::BuildWonder { kind: wonder, tile });
        }
        if !self.world.can_place_building(owner, kind, tile)
            || !self.world.factions[&owner]
                .resources
                .can_afford(self.world.site_cost(owner, kind, tile))
        {
            return None;
        }
        if let Some(capacity) = self.world.workplace_capacity(kind, tile) {
            if capacity == 0 {
                return None;
            }
            if let Some(citizen) = self
                .selected_citizens()
                .filter(|&id| !self.has_placement_order(id))
                .filter(|&id| self.world.builder_candidate(owner, id).is_some())
                .min_by_key(|id| {
                    let worker = &self.world.units[id];
                    let point = rise_core::Vec2::from_tile(tile.0, tile.1);
                    (
                        !worker.is_idle_citizen(),
                        worker.pos.distance_sq(point),
                        worker.id,
                    )
                })
            {
                return Some(Command::Manage(ManagementOrder::Staff(
                    rise_core::Staffing::NewSite {
                        citizen,
                        kind,
                        tile,
                    },
                )));
            }
        }
        Some(Command::Build { kind, tile })
    }

    fn owned_building_at(
        &self,
        pos: rise_core::Vec2,
        eligible: impl Fn(&rise_core::Building) -> bool,
    ) -> Option<EntityId> {
        self.world
            .buildings
            .values()
            .filter(|building| building.owner == self.local_faction && eligible(building))
            .filter(|building| self.camera.hits_building(pos, building))
            .min_by_key(|building| building.center().distance_sq(pos))
            .map(|building| building.id)
    }

    fn friendly_at(&self, pos: rise_core::Vec2) -> Option<EntityId> {
        let hit_building = self.owned_building_at(pos, |_| true);
        let hit_unit = self
            .world
            .units
            .values()
            .filter(|u| u.owner == self.local_faction && u.hp > 0)
            .filter_map(|u| {
                self.camera
                    .unit_hit(pos, u, &self.world, &self.battle)
                    .map(|hit| (hit, self.battle.feet(u).distance_sq(pos), u.id))
            })
            .min();
        match (hit_building, hit_unit) {
            (Some(building), Some((hit, _, unit))) => {
                let prefer_unit =
                    hit == rise_render::UnitHit::Body || self.selected.as_slice() == [building];
                Some(if prefer_unit && self.selected.as_slice() != [unit] {
                    unit
                } else {
                    building
                })
            }
            (None, Some((_, _, unit))) => Some(unit),
            (building, None) => building,
        }
    }

    fn select_near(&mut self, pos: rise_core::Vec2) {
        self.selected = self
            .friendly_at(pos)
            .or_else(|| self.project_at(pos).map(|work| work.builder))
            .into_iter()
            .collect();
    }

    fn selected_combatants(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.selected.iter().copied().filter(|id| {
            self.world.units.get(id).is_some_and(|unit| {
                unit.owner == self.local_faction && unit.hp > 0 && unit.kind.is_combatant()
            })
        })
    }

    fn issue_attack_order(&mut self, pos: rise_core::Vec2, target: Option<EntityId>) {
        if let Some(order) = self.contest_order(pos) {
            self.pending_commands.push(order);
            return;
        }
        if let Some(enemy) = target {
            if let Some(attack) = self.engagement(enemy).order(enemy) {
                self.pending_commands.push(attack);
            }
            return;
        }
        let units: Vec<_> = self.selected_combatants().collect();
        if !units.is_empty() {
            self.pending_commands.push(self.travel(
                units,
                pos,
                rise_core::sim::MarchMode::AttackMove,
            ));
        }
    }

    fn issue_context_order(&mut self, pos: rise_core::Vec2) {
        if self.join_crew(pos) {
            return;
        }
        if let Some(order) = self
            .context_maneuver(pos)
            .or_else(|| self.contest_order(pos))
            .or_else(|| self.merchant_order(pos))
            .or_else(|| self.survey_order(pos))
        {
            self.pending_commands.push(order);
            return;
        }
        let units: Vec<EntityId> = self.mobile_units().collect();
        if units.is_empty() {
            self.set_selected_rally(pos);
            return;
        }
        if let Some(target) = self.find_enemy_target(pos) {
            let group = self.engagement(target);
            if group.is_empty() {
                self.pending_commands.push(self.travel(
                    units,
                    pos,
                    rise_core::sim::MarchMode::Move,
                ));
            } else if let Some(attack) = group.order(target) {
                self.pending_commands.push(attack);
            }
            return;
        }
        if let Some(site) = self.remembered_at(pos)
            && self.selected_combatants().next().is_some()
        {
            self.issue_attack_order(site.center(), None);
            return;
        }
        let has_citizen = units
            .iter()
            .any(|id| self.world.units[id].kind == UnitKind::Citizen);
        if has_citizen
            && let Some(building) =
                self.owned_building_at(pos, |b| b.kind.worker_resource().is_some())
        {
            self.pending_commands
                .push(Command::Work { units, building });
            return;
        }
        if has_citizen && let Some(node) = self.deposit_at(pos) {
            self.pending_commands.push(Command::Gather {
                units,
                node: node.id,
            });
            return;
        }
        self.pending_commands
            .push(self.travel(units, pos, rise_core::sim::MarchMode::Move));
    }

    fn remembered_at(&self, pos: rise_core::Vec2) -> Option<rise_core::vision::KnownBuilding> {
        self.world
            .known_buildings(self.local_faction)
            .filter(|b| {
                b.hp.is_none()
                    && self.world.hostile(self.local_faction, b.owner)
                    && self.camera.hits_structure(pos, b.center(), b.kind)
            })
            .min_by_key(|b| b.center().distance_sq(pos))
    }

    fn deposit_at(&self, pos: rise_core::Vec2) -> Option<rise_core::vision::KnownDeposit> {
        self.world
            .known_deposits(self.local_faction)
            .filter(|node| self.camera.hits_resource(pos, node.pos))
            .min_by_key(|node| node.pos.distance_sq(pos))
    }

    fn rare_at(&self, pos: rise_core::Vec2) -> Option<&RareSite> {
        self.world
            .discovered_rares(self.local_faction)
            .filter(|site| self.camera.hits_resource(pos, site.pos))
            .min_by_key(|site| site.pos.distance_sq(pos))
    }

    fn merchant_order(&self, pos: rise_core::Vec2) -> Option<Command> {
        let site = self.rare_at(pos)?;
        let merchant = self.selected.iter().copied().find(|id| {
            self.world
                .units
                .get(id)
                .is_some_and(|unit| unit.kind == UnitKind::Merchant)
        })?;
        Some(Command::DeployMerchant {
            merchant,
            site: site.id,
        })
    }

    fn unit_label(&self, id: EntityId, kind: UnitKind, age: Age) -> String {
        let label = kind.era_label(age);
        let Some((rare, deployment)) = self.world.merchant_assignment(id) else {
            return label.into();
        };
        let name = rare.spec().label;
        match deployment {
            MerchantDeployment::Approaching => format!("{label}: heading to {name}"),
            MerchantDeployment::SettingUp(ticks) => {
                let seconds = u32::from(ticks).div_ceil(TICKS_PER_SECOND);
                format!("{label}: deploying at {name} ({seconds}s)")
            }
            MerchantDeployment::Trading => format!("{label}: trading {name}"),
        }
    }

    fn find_enemy_target(&self, pos: rise_core::Vec2) -> Option<EntityId> {
        self.foreign_at(pos)
            .filter(|(_, owner)| self.world.hostile(self.local_faction, *owner))
            .map(|(id, _)| id)
    }

    fn foreign_at(&self, pos: rise_core::Vec2) -> Option<(EntityId, FactionId)> {
        let other_unit = self
            .world
            .units
            .values()
            .filter(|unit| {
                unit.owner != self.local_faction
                    && self
                        .camera
                        .unit_hit(pos, unit, &self.world, &self.battle)
                        .is_some()
                    && {
                        let tile = unit.pos.to_tile();
                        self.world.visibility_at(self.local_faction, tile.0, tile.1)
                            == rise_core::Visibility::Visible
                    }
            })
            .min_by_key(|unit| self.battle.feet(unit).distance_sq(pos))
            .map(|unit| (unit.id, unit.owner));
        if other_unit.is_some() {
            return other_unit;
        }
        self.world
            .buildings
            .values()
            .filter(|building| {
                building.owner != self.local_faction
                    && self.camera.hits_building(pos, building)
                    && self.world.visibility_at(
                        self.local_faction,
                        building.tile.0,
                        building.tile.1,
                    ) == rise_core::Visibility::Visible
            })
            .min_by_key(|building| building.center().distance_sq(pos))
            .map(|building| (building.id, building.owner))
    }

    pub(crate) fn cancel_training(&mut self) {
        if let Some(b) = self.selected_building().filter(|b| !b.queue.is_empty()) {
            self.pending_commands
                .push(Command::Manage(ManagementOrder::CancelTraining(b.id)));
        }
    }

    pub(crate) fn stop_selected(&mut self) {
        let units = self
            .selected
            .iter()
            .copied()
            .filter(|id| self.world.units.contains_key(id))
            .collect();
        self.pending_commands
            .push(Command::Manage(ManagementOrder::Stop(units)));
        self.cancel_mode();
    }

    pub(crate) fn queue_train(&mut self, kind: UnitKind) {
        let producer = self
            .selected_building()
            .filter(|b| b.kind.can_train(kind))
            .map(|b| b.id);
        if let Some(building) = producer {
            self.pending_commands
                .push(Command::Train { building, kind });
        }
    }

    pub(crate) fn plan_solo(&mut self) {
        let commands = std::mem::take(&mut self.pending_commands);
        if !commands.is_empty() && self.world.winner.is_none() {
            if !self.world.is_free_play() {
                let origin = self
                    .recording
                    .get_or_insert_with(|| Recording::begin(&self.world));
                origin.plan(self.world.tick, self.local_faction, commands.clone());
            }
            self.apply_plans(self.local_faction, &commands);
        }
        self.prune_selection();
    }

    fn apply_plans(&mut self, actor: FactionId, commands: &[Command]) {
        for order in commands {
            let report = self.world.apply_command(actor, order);
            if let Some(recording) = &mut self.recording {
                recording.observe(&self.world, &report);
            }
            self.report_events(&report);
        }
    }

    pub(crate) fn tick_solo(&mut self) {
        let mut all_cmds: Vec<(FactionId, Command)> = self
            .pending_commands
            .drain(..)
            .map(|c| (self.local_faction, c))
            .collect();
        self.step_match(&mut all_cmds);
    }

    pub(crate) fn take_submission_turn(&mut self) -> Option<u64> {
        let turn = self.world.tick.0 / TICKS_PER_TURN;
        if self.sub_tick != 0 || !self.committed_turns.is_empty() || turn != self.next_submit_turn {
            return None;
        }
        self.next_submit_turn += 1;
        Some(turn)
    }

    pub(crate) fn tick_lockstep(&mut self) -> bool {
        let mut commands = if self.sub_tick == 0 {
            let Some(batch) = self.committed_turns.pop_front() else {
                return false;
            };
            self.take_over_seats(&batch.ai_takeovers);
            batch.commands
        } else {
            Vec::new()
        };
        self.step_match(&mut commands);
        self.sub_tick = (self.sub_tick + 1) % TICKS_PER_TURN;
        true
    }

    fn step_match(&mut self, commands: &mut Vec<(FactionId, Command)>) {
        if self.world.winner.is_some() {
            return;
        }
        if self.world.is_free_play() {
            let report = self.world.step(commands);
            self.apply_report(report);
            return;
        }
        self.append_ai_commands(commands);
        let log = self
            .recording
            .get_or_insert_with(|| Recording::begin(&self.world));
        log.turn(self.world.tick, commands);
        let report = self.world.step(commands);
        log.observe(&self.world, &report);
        if let Err(problem) = log.capture(&self.world) {
            self.replay_problem(problem);
        }
        self.apply_report(report);
    }

    fn apply_report(&mut self, report: rise_core::sim::TickReport) {
        if self.history.sample_due(&self.world) {
            std::rc::Rc::make_mut(&mut self.history).resync(&self.world);
        }
        self.report_events(&report);
        self.battle.advance(&self.world, self.local_faction, report);
        self.prune_selection();
    }

    pub(crate) fn resync_world(&mut self, world: World) {
        self.recording = None;
        std::rc::Rc::make_mut(&mut self.history).resync(&world);
        self.world = world;
        self.bulletins.clear();
        self.battle = rise_render::battle::BattleView::for_world(&self.world, self.local_faction);
        self.sub_tick = 0;
        self.next_submit_turn = self.world.tick.0 / TICKS_PER_TURN + 1;
        self.committed_turns.clear();
        self.prune_selection();
    }

    fn append_ai_commands(&self, out: &mut Vec<(FactionId, Command)>) {
        for &ai_fid in &self.ai_factions {
            for cmd in ai::decide_at_difficulty(&self.world, ai_fid, self.difficulty) {
                out.push((ai_fid, cmd));
            }
        }
    }

    fn prune_selection(&mut self) {
        if let MapMode::Trade(draft) = self.camera.map {
            self.camera.map = MapMode::Trade(self.trade_view(draft));
        }
        let local_faction = self.local_faction;
        let world = &self.world;
        self.selected.retain(|id| {
            world
                .units
                .get(id)
                .is_some_and(|unit| unit.owner == local_faction && unit.hp > 0)
                || world
                    .buildings
                    .get(id)
                    .is_some_and(|building| building.owner == local_faction && building.hp > 0)
        });
        for group in &mut self.groups {
            group.retain(|id| {
                world
                    .units
                    .get(id)
                    .is_some_and(|unit| unit.owner == local_faction && unit.hp > 0)
                    || world
                        .flights()
                        .any(|(_, f)| f.owner() == local_faction && f.carries(*id))
            });
        }
        let target_selection_lost = match self.command_mode {
            CommandMode::Attack => self.selected_combatants().next().is_none(),
            CommandMode::Waypoint => self.mobile_units().next().is_none(),
            CommandMode::Target(goal) => !self.offers_order(FieldOrder::Target(goal)),
            CommandMode::Garrison => !self.has_selected_citizen(),
            CommandMode::Flight(service) => self.selected_offer(service).is_err(),
            CommandMode::Rally => self.producer().is_none(),
            CommandMode::Select | CommandMode::Place(_) => false,
        };
        if target_selection_lost {
            self.cancel_mode();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hud_counts_attrition_and_supply_only_after_defender_research() {
        let mut state = MatchState::solo(17, "Player", Nation::Rome);
        let capital = state
            .world
            .buildings
            .values()
            .find(|b| b.owner != state.local_faction && b.kind == BuildingKind::City)
            .unwrap();
        let (foe, near) = (capital.owner, capital.center());
        let far = (0..state.world.map.height)
            .flat_map(|y| (0..state.world.map.width).map(move |x| (x, y)))
            .filter(|&(x, y)| state.world.map.owner_at(x, y) == Some(foe))
            .map(|(x, y)| rise_core::Vec2::from_tile(x, y))
            .max_by_key(|&pos| near.distance_sq(pos))
            .unwrap();
        let army = [
            (UnitKind::Hoplite, near),
            (UnitKind::Hoplite, far),
            (UnitKind::SupplyWagon, near),
        ];
        for (unit, (kind, pos)) in state
            .world
            .units
            .values_mut()
            .filter(|u| u.owner == state.local_faction)
            .zip(army)
        {
            unit.kind = kind;
            unit.pos = pos;
            unit.order = Order::Construct;
            if kind == UnitKind::Hoplite {
                state.selected.push(unit.id);
            }
        }
        assert_eq!(state.hud().attrition, AttritionCounts::default());
        let tower = state
            .world
            .buildings
            .values_mut()
            .find(|b| b.owner == foe && b.kind == BuildingKind::Library)
            .unwrap();
        tower.kind = BuildingKind::Watchtower;
        tower.tile = (1, 1);
        let tower = tower.id;
        state.world.step(&[(
            foe,
            Command::Research(rise_core::ResearchOrder::Allegiance { tower }),
        )]);
        let AllegianceStatus::Researching(remaining) = state.world.allegiance(foe) else {
            unreachable!("expected active Watchtower research");
        };
        for _ in 0..remaining {
            state.world.step(&[]);
        }
        assert_eq!(
            state.hud().attrition,
            AttritionCounts {
                exposed: 1,
                supplied: 1
            }
        );
    }

    #[test]
    fn bell_covers_a_city_and_reverses_while_workers_are_still_outside() {
        let mut state = MatchState::solo(17, "Player", Nation::Rome);
        state.quick_select(QuickSelect::Building(BuildingKind::City));
        let city = state.selected[0];
        let n = state.hud().local_workers;
        assert!(n > 0);
        state.town_bell();
        let command = state.pending_commands.pop().unwrap();
        state.world.apply_command(state.local_faction, &command);
        assert_eq!(state.hud().garrison.unwrap().approaching, n);
        state.town_bell();
        assert_eq!(
            state.pending_commands.pop(),
            Some(Command::Shelter {
                city,
                order: ShelterOrder::Release
            })
        );
        state.quick_select(QuickSelect::Building(BuildingKind::Library));
        state.town_bell();
        assert!(state.pending_commands.is_empty());
    }

    #[test]
    fn garrison_targeting_dispatches_only_owned_citizens_and_cancels() {
        let mut state = MatchState::solo(17, "Player", Nation::Rome);
        let citizen = state
            .world
            .units
            .values()
            .find(|u| u.owner == state.local_faction && u.kind == UnitKind::Citizen)
            .unwrap()
            .id;
        let scout = state
            .world
            .units
            .values()
            .find(|u| u.owner == state.local_faction && u.kind == UnitKind::Scout)
            .unwrap()
            .id;
        let rival = state
            .world
            .units
            .values()
            .find(|u| u.owner != state.local_faction && u.kind == UnitKind::Citizen)
            .unwrap()
            .id;
        let city = state
            .world
            .buildings
            .values()
            .find(|b| b.owner == state.local_faction && b.kind == BuildingKind::City)
            .unwrap();
        let (city_id, center) = (city.id, city.center());
        state
            .camera
            .focus_tile(center.to_tile().0, center.to_tile().1);
        let (x, y) = state.camera.world_to_screen(center);
        state.selected = vec![citizen, scout, rival];
        state.start_garrison_targeting();
        state.handle_click(x, y, ClickKind::Order);
        assert_eq!(state.hud().command_mode, CommandMode::Select);
        assert!(state.pending_commands.is_empty());
        state.start_garrison_targeting();
        state.cancel_mode();
        assert_eq!(state.hud().command_mode, CommandMode::Select);
        state.start_garrison_targeting();
        state.handle_click(x, y, ClickKind::Select);
        assert_eq!(
            state.pending_commands.pop(),
            Some(Command::Shelter {
                city: city_id,
                order: ShelterOrder::Enter(vec![citizen])
            })
        );
        assert_eq!(state.hud().command_mode, CommandMode::Select);
        state.selected = vec![city_id];
        assert_eq!(state.hud().garrison.unwrap().occupied, 0);
        state.ungarrison();
        assert!(state.pending_commands.is_empty());
    }

    #[test]
    fn occupation_hud_shows_deadlines_only_to_the_involved_players() {
        let mut state = MatchState::solo(17, "Player", Nation::Rome);
        state.world = World::new_skirmish(7, &["Rome", "Egypt", "Greece"]);
        let city = state
            .world
            .buildings
            .values_mut()
            .find(|b| b.owner == FactionId(1) && b.kind == BuildingKind::City)
            .unwrap();
        city.hp = 1;
        let (id, tile, center) = (city.id, city.tile, city.center());
        let infantry = state
            .world
            .units
            .values_mut()
            .find(|u| u.owner == FactionId(0))
            .unwrap();
        infantry.kind = UnitKind::Hoplite;
        infantry.pos = center;
        let unit = infantry.id;
        state.world.recompute_vision();
        state.world.step(&[(
            FactionId(0),
            Command::Attack {
                units: vec![unit],
                target: id,
            },
        )]);
        let (x, y) = state
            .camera
            .world_to_screen(rise_core::Vec2::from_tile(tile.0, tile.1));
        state.handle_hover(x, y);

        let attacker = state.hud();
        assert_eq!(
            attacker.capital_notices,
            ["Egypt capital secured  ·  Annex nation in 3:00"]
        );
        assert_eq!(
            attacker.city_notice.as_deref(),
            Some("Capital occupied by Rome | Assimilation in 2:00")
        );
        state.local_faction = FactionId(1);
        state.selected = vec![id];
        let defender = state.hud();
        assert_eq!(
            defender.capital_notices,
            ["Retake your capital  ·  Defeat in 3:00"]
        );
        assert_eq!(defender.city_notice, attacker.city_notice);
        assert_eq!(defender.selected_building, None);
        state.local_faction = FactionId(2);
        let uninvolved = state.hud();
        assert!(uninvolved.capital_notices.is_empty());
        assert_eq!(uninvolved.city_notice, None);
    }

    #[test]
    fn control_groups_persist_replace_and_prune_after_resync() {
        let mut state = MatchState::solo(17, "Player", Nation::Rome);
        let mut unit = state.world.units.values().next().unwrap().clone();
        state.world.units.clear();
        unit.owner = state.local_faction;
        unit.hp = 100;
        unit.id = EntityId(100);
        unit.pos = rise_core::Vec2::from_tile(5, 6);
        state.world.units.insert(unit.id, unit.clone());
        unit.id = EntityId(101);
        state.world.units.insert(unit.id, unit.clone());
        unit.id = EntityId(102);
        unit.owner = FactionId(1);
        state.world.units.insert(unit.id, unit);

        state.selected = vec![EntityId(100), EntityId(102)];
        state.assign_group(0);
        state.selected.clear();
        state.assign_group(0);
        state.recall_group(0);
        assert_eq!(state.selected, vec![EntityId(100)]);
        state.recall_group(0);
        assert_eq!((state.camera.center_x, state.camera.center_y), (5.0, 6.0));
        state.selected = vec![EntityId(100), EntityId(101)];
        state.assign_group(0);
        assert_eq!(state.hud().group_sizes[0], 2);
        let mut world = state.world.clone();
        world.units.get_mut(&EntityId(100)).unwrap().hp = 0;
        world.units.get_mut(&EntityId(101)).unwrap().owner = FactionId(1);
        state.resync_world(world);
        assert_eq!(state.hud().group_sizes[0], 0);
        assert!(state.selected.is_empty());
    }

    #[test]
    fn armed_attack_targets_visible_enemies_or_ground_with_owned_combatants() {
        let mut state = MatchState::solo(17, "Player", Nation::Rome);
        let mut unit = state.world.units.values().next().unwrap().clone();
        state.world.units.clear();
        unit.owner = state.local_faction;
        unit.hp = 100;
        unit.kind = UnitKind::Hoplite;
        unit.id = EntityId(100);
        unit.pos = rise_core::Vec2::from_tile(10, 10);
        state.world.units.insert(unit.id, unit.clone());
        unit.kind = UnitKind::Citizen;
        unit.id = EntityId(101);
        state.world.units.insert(unit.id, unit.clone());
        unit.kind = UnitKind::Hoplite;
        unit.owner = FactionId(1);
        unit.id = EntityId(102);
        unit.pos = rise_core::Vec2::from_tile(11, 10);
        state.world.units.insert(unit.id, unit);
        state.world.recompute_vision();
        state.camera.focus_tile(10, 10);
        state.selected = vec![EntityId(100), EntityId(101), EntityId(102)];
        state.start_attack_targeting();
        assert_eq!(state.hud().combat, CombatControls::Targeting);
        let (x, y) = state
            .camera
            .world_to_screen(rise_core::Vec2::from_tile(11, 10));
        state.handle_click(x, y, ClickKind::Select);
        assert_eq!(
            state.pending_commands.pop(),
            Some(Command::Attack {
                units: vec![EntityId(100)],
                target: EntityId(102),
            })
        );
        assert_eq!(state.hud().combat, CombatControls::Ready);

        state.start_attack_targeting();
        let ground = rise_core::Vec2::from_tile(20, 20);
        let (x, y) = state.camera.world_to_screen(ground);
        let expected = state.camera.screen_to_world(x, y);
        state.handle_click(x, y, ClickKind::Select);
        assert_eq!(
            state.pending_commands.pop(),
            Some(Command::AttackMove {
                units: vec![EntityId(100)],
                target: expected,
            })
        );
        state.start_attack_targeting();
        state.handle_click(x, y, ClickKind::Order);
        assert!(state.pending_commands.is_empty());
        assert_eq!(state.hud().combat, CombatControls::Ready);
        state.start_attack_targeting();
        state.start_build(BuildChoice::Building(BuildingKind::City));
        assert_eq!(state.hud().combat, CombatControls::Ready);
        state.start_attack_targeting();
        assert_eq!(state.command_mode, CommandMode::Attack);
        state.cancel_mode();
        assert_eq!(state.hud().combat, CombatControls::Ready);
    }

    #[test]
    fn a_delayed_commit_does_not_send_inputs_for_unplayed_turns() {
        let mut state = MatchState::solo(17, "Player", Nation::Rome);
        assert_eq!(state.take_submission_turn(), Some(0));
        for _ in 0..TICKS_PER_TURN * 2 {
            assert!(!state.tick_lockstep());
            assert_eq!(state.take_submission_turn(), None);
        }

        state.committed_turns.push_back(TurnBatch {
            turn: 0,
            ai_takeovers: Vec::new(),
            commands: Vec::new(),
        });
        for _ in 0..TICKS_PER_TURN {
            assert_eq!(state.take_submission_turn(), None);
            assert!(state.tick_lockstep());
        }
        assert_eq!(state.take_submission_turn(), Some(1));
    }

    #[test]
    fn selected_city_is_pickable_over_workers_and_reports_its_production() {
        let mut state = MatchState::solo(17, "Player", Nation::Rome);
        let city = state
            .world
            .buildings
            .values()
            .find(|building| {
                building.owner == state.local_faction && building.kind == BuildingKind::City
            })
            .expect("skirmish starts with a city");
        let city_id = city.id;
        let center = city.center();
        let local_faction = state.local_faction;
        for unit in state
            .world
            .units
            .values_mut()
            .filter(|unit| unit.owner == local_faction)
        {
            unit.pos = center;
        }
        state
            .world
            .buildings
            .get_mut(&city_id)
            .unwrap()
            .queue
            .push_back(rise_core::TrainOrder {
                kind: UnitKind::Citizen,
                ticks_left: 37,
                price: UnitKind::Citizen.spec().cost,
            });

        let (x, y) = state.camera.world_to_screen(center);
        state.handle_click(x, y, ClickKind::Select);
        let hud = state.hud();

        assert_eq!(state.selected, vec![city_id]);
        assert_eq!(hud.selected_label, "City");
        assert_eq!(hud.selected_building, Some(BuildingKind::City));
        assert_eq!(hud.production, Some((UnitKind::Citizen, 37, 1)));
        state.handle_click(x, y, ClickKind::Select);
        assert!(state.world.units.contains_key(&state.selected[0]));
    }

    #[test]
    fn training_requires_a_selected_owned_producer() {
        let mut state = MatchState::solo(23, "Player", Nation::Rome);
        state.queue_train(UnitKind::Citizen);
        assert!(state.pending_commands.is_empty());

        let city_id = state
            .world
            .buildings
            .values()
            .find(|building| {
                building.owner == state.local_faction && building.kind == BuildingKind::City
            })
            .unwrap()
            .id;
        state.selected.push(city_id);
        state.queue_train(UnitKind::Citizen);
        assert_eq!(
            state.pending_commands,
            vec![Command::Train {
                building: city_id,
                kind: UnitKind::Citizen,
            }]
        );
        state.queue_train(UnitKind::Siege);
        assert_eq!(state.pending_commands.len(), 1);
    }

    #[test]
    fn quick_select_cycles_owned_idle_citizens_and_preserves_state_when_absent() {
        let mut state = MatchState::solo(17, "Player", Nation::Rome);
        let mut unit = state.world.units.values().next().unwrap().clone();
        state.world.units.clear();
        unit.owner = state.local_faction;
        unit.kind = UnitKind::Citizen;
        unit.order = Order::Idle;
        unit.id = EntityId(100);
        unit.pos = rise_core::Vec2::from_tile(3, 4);
        state.world.units.insert(unit.id, unit.clone());
        unit.id = EntityId(200);
        unit.pos = rise_core::Vec2::from_tile(8, 9);
        state.world.units.insert(unit.id, unit.clone());
        unit.id = EntityId(150);
        unit.owner = FactionId(1);
        state.world.units.insert(unit.id, unit.clone());
        unit.id = EntityId(250);
        unit.owner = state.local_faction;
        unit.order = Order::MoveTo(unit.pos);
        state.world.units.insert(unit.id, unit);

        assert_eq!(state.hud().idle_citizens, 2);
        state.quick_select(QuickSelect::IdleCitizen);
        assert_eq!(state.selected, vec![EntityId(100)]);
        assert_eq!((state.camera.center_x, state.camera.center_y), (3.0, 4.0));
        assert!(state.hud().can_build);
        state.quick_select(QuickSelect::IdleCitizen);
        assert_eq!(state.selected, vec![EntityId(200)]);
        state.quick_select(QuickSelect::IdleCitizen);
        assert_eq!(state.selected, vec![EntityId(100)]);

        let placement = BuildChoice::Building(BuildingKind::City);
        state.start_build(placement);
        state.select_rect = Some(SelectRect {
            x0: 0.0,
            y0: 0.0,
            x1: 1.0,
            y1: 1.0,
        });
        state.quick_select(QuickSelect::Unit(UnitKind::Scout));
        assert_eq!(state.selected, vec![EntityId(100)]);
        assert_eq!(state.command_mode, CommandMode::Place(placement));
        assert!(state.select_rect.is_some());
        state.quick_select(QuickSelect::IdleCitizen);
        assert_eq!(state.command_mode, CommandMode::Select);
        assert!(state.select_rect.is_none());
        state.selected = vec![EntityId(150)];
        assert!(!state.hud().can_build);
    }

    #[test]
    fn box_select_prefers_military_over_workers() {
        let mut state = MatchState::solo(17, "Player", Nation::Rome);
        let mut unit = state.world.units.values().next().unwrap().clone();
        state.world.units.clear();
        unit.owner = state.local_faction;
        unit.pos = rise_core::Vec2::from_tile(5, 5);
        unit.id = EntityId(100);
        unit.kind = UnitKind::Citizen;
        state.world.units.insert(unit.id, unit.clone());
        unit.id = EntityId(101);
        unit.kind = UnitKind::Hoplite;
        state.world.units.insert(unit.id, unit.clone());
        unit.id = EntityId(102);
        unit.owner = FactionId(1);
        state.world.units.insert(unit.id, unit);
        let (x, y) = state
            .camera
            .world_to_screen(rise_core::Vec2::from_tile(5, 5));
        state.handle_box_select(SelectRect {
            x0: x - 1.0,
            y0: y - 1.0,
            x1: x + 1.0,
            y1: y + 1.0,
        });
        assert_eq!(state.selected, vec![EntityId(101)]);
        assert!(!state.hud().can_build);
    }

    #[test]
    fn quick_select_distinguishes_scouts_military_and_owned_buildings() {
        let mut state = MatchState::solo(17, "Player", Nation::Rome);
        let mut unit = state.world.units.values().next().unwrap().clone();
        state.world.units.clear();
        unit.owner = state.local_faction;
        unit.kind = UnitKind::Scout;
        unit.id = EntityId(100);
        state.world.units.insert(unit.id, unit.clone());
        unit.kind = UnitKind::Hoplite;
        unit.id = EntityId(101);
        state.world.units.insert(unit.id, unit);

        let mut building = state.world.buildings.values().next().unwrap().clone();
        state.world.buildings.clear();
        building.owner = state.local_faction;
        building.kind = BuildingKind::Library;
        building.id = EntityId(200);
        state.world.buildings.insert(building.id, building.clone());
        building.owner = FactionId(1);
        building.id = EntityId(201);
        state.world.buildings.insert(building.id, building.clone());
        building.owner = state.local_faction;
        building.kind = BuildingKind::City;
        building.id = EntityId(202);
        state.world.buildings.insert(building.id, building);

        for (target, expected) in [
            (QuickSelect::Unit(UnitKind::Scout), EntityId(100)),
            (QuickSelect::Military, EntityId(101)),
            (QuickSelect::Building(BuildingKind::Library), EntityId(200)),
            (QuickSelect::Building(BuildingKind::City), EntityId(202)),
        ] {
            state.quick_select(target);
            assert_eq!(state.selected, vec![expected]);
        }
    }
}

#[cfg(test)]
mod picking_tests {
    use super::*;

    #[test]
    fn clicking_a_farm_workers_body_selects_them_and_the_roof_assigns_work() {
        let mut state = MatchState::solo(24, "Player", Nation::Greece);
        let farm = state
            .world
            .buildings
            .values()
            .find(|b| b.owner == state.local_faction && b.kind == BuildingKind::Farm)
            .unwrap();
        let target = farm.id;
        let worker = state
            .world
            .units
            .values()
            .find(|u| u.order == Order::Work(target))
            .unwrap()
            .id;
        let center = farm.center();
        for zoom in [1., 2.26, 3.4] {
            state.camera.zoom = zoom;
            state.selected.clear();
            let (x, y) = state.camera.world_to_screen(center);
            state.handle_click(x, y - zoom * 9., ClickKind::Select);
            assert_eq!(state.selected, [worker]);
            state.handle_click(x, y - zoom * 30., ClickKind::Order);
            assert_eq!(
                state.pending_commands.pop(),
                Some(Command::Work {
                    units: vec![worker],
                    building: target
                })
            );
        }
    }

    #[test]
    fn both_camp_workers_stand_in_front_and_can_be_selected_individually() {
        let mut state = MatchState::solo(17, "Home", Nation::Rome);
        let owner = state.local_faction;
        let camp = state
            .world
            .buildings
            .values()
            .find(|b| b.owner == owner && b.kind == BuildingKind::Woodcutter)
            .unwrap();
        let site = camp.id;
        let center = camp.center();
        state.camera.focus_world(center);
        let checksum = state.world.checksum();
        for zoom in [1., 2.15, 3.4] {
            state.camera.zoom = zoom;
            let scene = rise_render::FrameScene::project(
                &state.world,
                owner,
                &state.camera,
                &[],
                &state.battle,
            );
            let positions = scene
                .units
                .iter()
                .filter(|u| state.world.units[&u.id].order == Order::Work(site))
                .map(|u| (u.id, u.sx, u.sy))
                .collect::<Vec<_>>();
            assert_eq!(positions.len(), 2);
            let (_, cy) = state.camera.world_to_screen(center);
            let spread = (positions[0].1 - positions[1].1).abs();
            assert!(spread > 18. * zoom);
            for (worker, x, y) in positions {
                assert!(y > cy, "worker at {x},{y} behind the roof at {cy}");
                state.selected.clear();
                state.handle_click(x, y - zoom * 8., ClickKind::Select);
                assert_eq!(state.selected, [worker]);
                state.selected.clear();
                state.handle_box_select(SelectRect {
                    x0: x - 6.,
                    y0: y - 10.,
                    x1: x + 6.,
                    y1: y + 2.,
                });
                assert_eq!(state.selected, [worker]);
            }
        }
        assert_eq!(checksum, state.world.checksum());
    }

    #[test]
    fn hidden_deposits_are_not_revealed_by_context_orders() {
        let mut state = MatchState::solo(24, "Player", Nation::Greece);
        state.quick_select(QuickSelect::Unit(UnitKind::Citizen));
        let pos = state
            .world
            .nodes
            .values()
            .find(|n| {
                let (x, y) = n.pos.to_tile();
                state.world.visibility_at(state.local_faction, x, y)
                    == rise_core::Visibility::Unexplored
            })
            .unwrap()
            .pos;
        let (x, y) = state.camera.world_to_screen(pos);
        state.handle_click(x, y, ClickKind::Order);
        assert!(matches!(
            state.pending_commands.last(),
            Some(Command::Move { .. })
        ));
    }
}

#[cfg(test)]
mod gesture_tests {
    use super::*;
    use crate::skirmish::SoloSetup;
    use rise_core::Nation;

    #[test]
    fn dragging_on_minimap_keeps_the_selection_and_moves_the_camera() {
        let mut m = MatchState::skirmish(11, "A", SoloSetup::new(Nation::Rome));
        m.quick_select(QuickSelect::Unit(UnitKind::Citizen));
        let selected = m.selected.clone();
        let (x0, y0, side) = m.camera.minimap_bounds();
        let (x1, y1) = (x0 + side * 0.75, y0 + side * 0.5);
        m.handle_box_select(SelectRect { x0, y0, x1, y1 });
        assert_eq!(m.selected, selected);
        assert_eq!(m.camera.center_x, (m.world.map.width * 3 / 4) as f32);
        assert_eq!(m.camera.center_y, (m.world.map.height / 2) as f32);
        assert!(m.select_rect.is_none());
    }
}
