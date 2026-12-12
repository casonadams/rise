use std::collections::VecDeque;

use rise_core::sim::{AllegianceStatus, AttritionState, CityStatus, GarrisonStatus, IncomeReading};
use rise_core::{
    Age, BuildingKind, Command, EntityId, FIXED_SCALE, FactionId, MerchantDeployment, Nation,
    Order, RareKind, RareSite, ResearchProject, Resources, ShelterOrder, TICKS_PER_SECOND,
    TechLevels, UnitKind, WonderKind, World, ai,
};
use rise_net::{SeatInfo, SeatKind, TICKS_PER_TURN, TurnBatch, build_world_from_seats};
use rise_render::{IsoCamera, SelectRect};
#[cfg(target_arch = "wasm32")]
use rise_render::{PlacementGhost, RenderOverlay};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BuildChoice {
    Building(BuildingKind),
    Wonder(WonderKind),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum QuickSelect {
    IdleCitizen,
    Scout,
    Military,
    Library,
    City,
}

fn is_idle_citizen(unit: &rise_core::sim::Unit) -> bool {
    unit.kind == UnitKind::Citizen && unit.order == Order::Idle
}

fn countdown(ticks: u64) -> String {
    let seconds = ticks.div_ceil(u64::from(TICKS_PER_SECOND));
    format!("{}:{:02}", seconds / 60, seconds % 60)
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
    Select,
    Attack,
    Garrison,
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
    pub(crate) resources: Resources,
    pub(crate) income: [IncomeReading; 6],
    pub(crate) age: Age,
    pub(crate) tech: TechLevels,
    pub(crate) research: Vec<(ResearchProject, Option<u32>)>,
    pub(crate) tower_research: Option<TowerResearch>,
    pub(crate) cities: (usize, usize),
    pub(crate) city_notice: Option<String>,
    pub(crate) capital_notices: Vec<String>,
    pub(crate) construction: Option<(BuildingKind, u32)>,
    pub(crate) hovered_rare: Option<RareKind>,
    pub(crate) connected_rares: Vec<RareKind>,
    pub(crate) wonder_points: u16,
    pub(crate) pop_used: u16,
    pub(crate) pop_cap: u16,
    pub(crate) tick: u64,
    pub(crate) selected_count: usize,
    pub(crate) attrition: AttritionCounts,
    pub(crate) group_sizes: [usize; 10],
    pub(crate) combat: CombatControls,
    pub(crate) can_build: bool,
    pub(crate) garrison: Option<GarrisonStatus>,
    pub(crate) idle_citizens: usize,
    pub(crate) selected_label: String,
    pub(crate) selected_building: Option<BuildingKind>,
    pub(crate) production: Option<(UnitKind, u16, usize)>,
    pub(crate) command_mode: CommandMode,
    pub(crate) winner: Option<String>,
    pub(crate) player_won: bool,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            resources: Resources::starting(),
            income: [IncomeReading::default(); 6],
            age: Age::Ancient,
            tech: TechLevels::default(),
            research: Vec::new(),
            tower_research: None,
            cities: (0, 0),
            city_notice: None,
            capital_notices: Vec::new(),
            construction: None,
            hovered_rare: None,
            connected_rares: Vec::new(),
            wonder_points: 0,
            pop_used: 0,
            pop_cap: 0,
            tick: 0,
            selected_count: 0,
            attrition: AttritionCounts::default(),
            group_sizes: [0; 10],
            combat: CombatControls::Unavailable,
            can_build: false,
            garrison: None,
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
    pub(crate) local_faction: FactionId,
    pub(crate) ai_factions: Vec<FactionId>,
    pub(crate) camera: IsoCamera,
    pub(crate) selected: Vec<EntityId>,
    groups: [Vec<EntityId>; 10],
    pub(crate) pending_commands: Vec<Command>,
    pub(crate) committed_turns: VecDeque<TurnBatch>,
    pub(crate) sub_tick: u64,
    next_submit_turn: u64,
    command_mode: CommandMode,
    pub(crate) hover_tile: Option<(i32, i32)>,
    pub(crate) select_rect: Option<SelectRect>,
}

fn production_status(building: &rise_core::Building) -> Option<(UnitKind, u16, usize)> {
    let front = building.queue.front()?;
    Some((front.kind, front.ticks_left, building.queue.len()))
}

impl MatchState {
    pub(crate) fn hud(&self) -> HudState {
        let Some(f) = self.world.factions.get(&self.local_faction) else {
            return HudState::default();
        };
        let selected_building = self.selected_building();
        let winner = self
            .world
            .winner
            .and_then(|w| self.world.factions.get(&w).map(|f| f.name.clone()));
        let connected_rares = self.connected_rare_kinds();
        HudState {
            resources: f.resources,
            income: self.world.commerce_income(self.local_faction),
            age: f.age,
            tech: f.tech,
            research: self.world.research_jobs(self.local_faction).collect(),
            tower_research: self.tower_research(selected_building),
            cities: (
                self.world.city_count(self.local_faction),
                self.world.city_limit(self.local_faction),
            ),
            city_notice: self.city_notice(),
            capital_notices: self.capital_notices(),
            construction: self
                .world
                .construction_sites(self.local_faction)
                .next()
                .map(|(kind, _, ticks)| (kind, ticks)),
            hovered_rare: self
                .hover_tile
                .and_then(|tile| self.rare_at(tile))
                .map(|site| site.kind),
            connected_rares,
            wonder_points: self.world.wonder_points(self.local_faction),
            pop_used: self.world.population_used(self.local_faction),
            pop_cap: self.world.population_cap(self.local_faction),
            tick: self.world.tick.0,
            selected_count: self.selected.len(),
            attrition: self.selected_attrition(),
            group_sizes: std::array::from_fn(|slot| self.groups[slot].len()),
            combat: self.combat_controls(),
            can_build: self.has_selected_citizen(),
            garrison: selected_building.and_then(|b| self.world.city_garrison(b.id)),
            idle_citizens: self.idle_citizen_count(),
            selected_label: self.selection_label(f.age),
            selected_building: self.selected_producer_kind(selected_building),
            production: selected_building.and_then(production_status),
            command_mode: self.command_mode,
            winner,
            player_won: self.world.winner == Some(self.local_faction),
        }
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

    fn city_notice(&self) -> Option<String> {
        let hovered = self.hover_tile.and_then(|tile| self.visible_city_at(tile));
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
                    Some(format!("Capital lost | Retake it in {time}"))
                } else if siege.occupier == self.local_faction {
                    let name = &self.world.factions.get(&siege.defender)?.name;
                    Some(format!("{name} capital secured | Hold for {time}"))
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

    fn idle_citizen_count(&self) -> usize {
        self.world
            .units
            .values()
            .filter(|unit| unit.owner == self.local_faction && is_idle_citizen(unit))
            .count()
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

    pub(crate) fn from_seats(seed: u64, seats: &[SeatInfo], local_faction: FactionId) -> Self {
        let world = build_world_from_seats(seed, seats);
        let ai_factions = seats
            .iter()
            .filter(|s| matches!(s.kind, SeatKind::Ai))
            .map(|s| s.faction)
            .collect();
        Self::from_world(world, local_faction, ai_factions)
    }

    pub(crate) fn solo(seed: u64, player_name: &str, nation: Nation) -> Self {
        let rival_nation = nation.next();
        let world = World::new_skirmish_with_nations(
            seed,
            &[(player_name, nation), ("Rival Empire", rival_nation)],
        );
        Self::from_world(world, FactionId(0), vec![FactionId(1)])
    }

    fn from_world(world: World, local_faction: FactionId, ai_factions: Vec<FactionId>) -> Self {
        let mut camera = IsoCamera::new(1280.0, 720.0);
        if let Some(city) = world
            .buildings
            .values()
            .find(|b| b.owner == local_faction && b.kind == BuildingKind::City)
        {
            camera.focus_tile(city.tile.0, city.tile.1);
        }
        Self {
            world,
            local_faction,
            ai_factions,
            camera,
            selected: Vec::new(),
            groups: std::array::from_fn(|_| Vec::new()),
            pending_commands: Vec::new(),
            committed_turns: VecDeque::new(),
            sub_tick: 0,
            next_submit_turn: 0,
            command_mode: CommandMode::Select,
            hover_tile: None,
            select_rect: None,
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn overlay(&self) -> RenderOverlay {
        let placement = match (self.command_mode, self.hover_tile) {
            (CommandMode::Place(choice), Some(tile)) => Some(PlacementGhost {
                kind: choice.building_kind(),
                tile,
                valid: self.placement_command(choice, tile).is_some(),
            }),
            _ => None,
        };
        RenderOverlay {
            viewer: self.local_faction,
            select_rect: self.select_rect,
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
        let Some(group) = self.groups.get(slot).filter(|group| !group.is_empty()) else {
            return;
        };
        let already_selected =
            self.selected.len() == group.len() && group.iter().all(|id| self.selected.contains(id));
        if already_selected {
            let (x, y) = self.world.units[&group[0]].pos.to_tile();
            self.camera.focus_tile(x, y);
        } else {
            self.selected.clone_from(group);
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

    pub(crate) fn ungarrison(&mut self) {
        if let Some(city) = self.selected_building().and_then(|building| {
            self.world
                .city_garrison(building.id)
                .filter(|status| status.occupied > 0)
                .map(|_| building.id)
        }) {
            self.pending_commands.push(Command::Shelter {
                city,
                order: ShelterOrder::Release,
            });
        }
    }

    pub(crate) fn cancel_mode(&mut self) {
        self.command_mode = CommandMode::Select;
        self.select_rect = None;
    }

    pub(crate) fn start_build(&mut self, choice: BuildChoice) {
        self.command_mode = CommandMode::Place(choice);
    }

    pub(crate) fn handle_hover(&mut self, x: f32, y: f32) {
        let pos = self.camera.screen_to_world(x, y);
        self.hover_tile = Some(pos.to_tile());
    }

    pub(crate) fn quick_select(&mut self, target: QuickSelect) {
        let candidates = || {
            self.world
                .units
                .values()
                .filter_map(|unit| {
                    let matches = match target {
                        QuickSelect::IdleCitizen => is_idle_citizen(unit),
                        QuickSelect::Scout => unit.kind == UnitKind::Scout,
                        QuickSelect::Military => unit.kind.is_combatant(),
                        QuickSelect::Library | QuickSelect::City => false,
                    };
                    (unit.owner == self.local_faction && matches).then_some((unit.id, unit.pos))
                })
                .chain(self.world.buildings.values().filter_map(|building| {
                    let matches = match target {
                        QuickSelect::Library => building.kind == BuildingKind::Library,
                        QuickSelect::City => building.kind == BuildingKind::City,
                        QuickSelect::IdleCitizen | QuickSelect::Scout | QuickSelect::Military => {
                            false
                        }
                    };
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
            self.selected.clear();
            self.selected.push(id);
            let (x, y) = pos.to_tile();
            self.camera.focus_tile(x, y);
            self.cancel_mode();
            self.select_rect = None;
        }
    }

    pub(crate) fn handle_box_select(&mut self, rect: SelectRect) {
        self.select_rect = None;
        self.cancel_mode();
        let mut units: Vec<EntityId> = self
            .world
            .units
            .values()
            .filter(|u| {
                if u.owner != self.local_faction {
                    return false;
                }
                let (sx, sy) = self.camera.world_to_screen(u.pos);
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

    pub(crate) fn handle_click(&mut self, x: f32, y: f32, button: u8) {
        if button == 0
            && let Some((tx, ty)) =
                self.camera
                    .minimap_hit_test(x, y, self.world.map.width, self.world.map.height)
        {
            self.click_minimap(tx, ty);
            return;
        }
        let world_pos = self.camera.screen_to_world(x, y);
        if button == 2 {
            if self.command_mode != CommandMode::Select {
                self.cancel_mode();
                return;
            }
            self.issue_context_order(world_pos);
            return;
        }
        if button == 0 {
            self.handle_primary_click(world_pos);
        }
    }

    fn handle_primary_click(&mut self, pos: rise_core::Vec2) {
        match self.command_mode {
            CommandMode::Select => self.select_near(pos),
            CommandMode::Attack => {
                let target =
                    self.find_enemy_target(pos, FIXED_SCALE * 2, rise_core::Visibility::Visible);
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
                if let Some(cmd) = self.placement_command(choice, pos.to_tile()) {
                    self.pending_commands.push(cmd);
                    self.command_mode = CommandMode::Select;
                }
            }
        }
    }

    fn click_minimap(&mut self, x: i32, y: i32) {
        if self.command_mode == CommandMode::Attack {
            self.issue_attack_order(rise_core::Vec2::from_tile(x, y), None);
            self.command_mode = CommandMode::Select;
        } else {
            self.camera.focus_tile(x, y);
        }
    }

    fn placement_command(&self, choice: BuildChoice, tile: (i32, i32)) -> Option<Command> {
        let owner = self.local_faction;
        let kind = choice.building_kind();
        if kind.requires_builder() {
            let builder = self
                .selected
                .iter()
                .copied()
                .find(|&id| self.world.can_start_construction(owner, id, kind, tile))?;
            return Some(Command::Construct {
                builder,
                kind,
                tile,
            });
        }
        self.world
            .can_place_building(owner, kind, tile)
            .then_some(match choice {
                BuildChoice::Building(kind) => Command::Build { kind, tile },
                BuildChoice::Wonder(kind) => Command::BuildWonder { kind, tile },
            })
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
            .filter(|building| {
                let half = FIXED_SCALE * building.kind.spec().footprint / 2;
                let dx = pos.x - building.center().x;
                let dy = pos.y - building.center().y;
                (dx - dy).abs() <= half && (-3 * half..=half).contains(&(dx + dy))
            })
            .min_by_key(|building| building.center().distance_sq(pos))
            .map(|building| building.id)
    }

    fn select_near(&mut self, pos: rise_core::Vec2) {
        let hit_building = self.owned_building_at(pos, |_| true);
        if let Some(id) = hit_building.filter(|id| self.selected.as_slice() != [*id]) {
            self.selected = vec![id];
            return;
        }
        let hit_unit = self
            .world
            .units
            .values()
            .filter(|unit| {
                unit.owner == self.local_faction && unit.pos.distance(pos) <= FIXED_SCALE + 400
            })
            .min_by_key(|unit| unit.pos.distance_sq(pos))
            .map(|unit| unit.id);
        self.selected = hit_unit.or(hit_building).into_iter().collect();
    }

    fn selected_combatants(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.selected.iter().copied().filter(|id| {
            self.world.units.get(id).is_some_and(|unit| {
                unit.owner == self.local_faction && unit.hp > 0 && unit.kind.is_combatant()
            })
        })
    }

    fn issue_attack_order(&mut self, pos: rise_core::Vec2, target: Option<EntityId>) {
        let units: Vec<_> = self.selected_combatants().collect();
        if units.is_empty() {
            return;
        }
        self.pending_commands.push(match target {
            Some(target) => Command::Attack { units, target },
            None => Command::AttackMove { units, target: pos },
        });
    }

    fn issue_context_order(&mut self, pos: rise_core::Vec2) {
        if let Some(order) = self.merchant_order(pos.to_tile()) {
            self.pending_commands.push(order);
            return;
        }
        let units: Vec<EntityId> = self
            .selected
            .iter()
            .copied()
            .filter(|id| self.world.units.contains_key(id))
            .collect();
        if units.is_empty() {
            self.set_selected_rally(pos);
            return;
        }
        let pick_radius = FIXED_SCALE * 2;
        if let Some(target) =
            self.find_enemy_target(pos, pick_radius, rise_core::Visibility::Explored)
        {
            self.pending_commands
                .push(Command::Attack { units, target });
            return;
        }
        let has_citizen = units
            .iter()
            .any(|id| self.world.units[id].kind == UnitKind::Citizen);
        if has_citizen
            && let Some(building) = self.world.buildings.values().find(|b| {
                b.owner == self.local_faction
                    && b.kind.worker_resource().is_some()
                    && b.center().to_tile() == pos.to_tile()
            })
        {
            self.pending_commands.push(Command::Work {
                units,
                building: building.id,
            });
            return;
        }
        if has_citizen
            && let Some(node) = self
                .world
                .nodes
                .values()
                .filter(|n| n.pos.distance(pos) <= pick_radius)
                .min_by_key(|n| n.pos.distance_sq(pos))
        {
            self.pending_commands.push(Command::Gather {
                units,
                node: node.id,
            });
            return;
        }
        self.pending_commands
            .push(Command::Move { units, target: pos });
    }

    fn set_selected_rally(&mut self, target: rise_core::Vec2) {
        if let Some(&building) = self
            .selected
            .first()
            .filter(|id| self.world.buildings.contains_key(id))
        {
            self.pending_commands
                .push(Command::SetRally { building, target });
        }
    }

    fn rare_at(&self, tile: (i32, i32)) -> Option<&RareSite> {
        self.world
            .discovered_rares(self.local_faction)
            .find(|site| site.pos.to_tile() == tile)
    }

    fn merchant_order(&self, tile: (i32, i32)) -> Option<Command> {
        let site = self.rare_at(tile)?;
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

    fn find_enemy_target(
        &self,
        pos: rise_core::Vec2,
        radius: i32,
        building_visibility: rise_core::Visibility,
    ) -> Option<EntityId> {
        let enemy_unit = self
            .world
            .units
            .values()
            .filter(|unit| {
                unit.owner != self.local_faction && unit.pos.distance(pos) <= radius && {
                    let tile = unit.pos.to_tile();
                    self.world.visibility_at(self.local_faction, tile.0, tile.1)
                        == rise_core::Visibility::Visible
                }
            })
            .min_by_key(|unit| unit.pos.distance_sq(pos))
            .map(|unit| unit.id);
        if enemy_unit.is_some() {
            return enemy_unit;
        }
        self.world
            .buildings
            .values()
            .filter(|building| {
                building.owner != self.local_faction
                    && building.center().distance(pos) <= radius
                    && {
                        let visibility = self.world.visibility_at(
                            self.local_faction,
                            building.tile.0,
                            building.tile.1,
                        );
                        visibility == rise_core::Visibility::Visible
                            || (building_visibility == rise_core::Visibility::Explored
                                && visibility == rise_core::Visibility::Explored)
                    }
            })
            .min_by_key(|building| building.center().distance_sq(pos))
            .map(|building| building.id)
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

    pub(crate) fn tick_solo(&mut self) {
        let mut all_cmds: Vec<(FactionId, Command)> = self
            .pending_commands
            .drain(..)
            .map(|c| (self.local_faction, c))
            .collect();
        self.append_ai_commands(&mut all_cmds);
        self.world.step(&all_cmds);
        self.prune_selection();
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
        if self.sub_tick == 0 {
            let Some(batch) = self.committed_turns.pop_front() else {
                return false;
            };
            let mut all_cmds = batch.commands;
            self.append_ai_commands(&mut all_cmds);
            self.world.step(&all_cmds);
        } else {
            let mut all_cmds = Vec::new();
            self.append_ai_commands(&mut all_cmds);
            self.world.step(&all_cmds);
        }
        self.sub_tick = (self.sub_tick + 1) % TICKS_PER_TURN;
        self.prune_selection();
        true
    }

    pub(crate) fn resync_world(&mut self, world: World) {
        self.world = world;
        self.sub_tick = 0;
        self.committed_turns.clear();
        self.prune_selection();
    }

    fn append_ai_commands(&self, out: &mut Vec<(FactionId, Command)>) {
        for &ai_fid in &self.ai_factions {
            for cmd in ai::decide_commands(&self.world, ai_fid) {
                out.push((ai_fid, cmd));
            }
        }
    }

    fn prune_selection(&mut self) {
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
            });
        }
        let target_selection_lost = match self.command_mode {
            CommandMode::Attack => self.selected_combatants().next().is_none(),
            CommandMode::Garrison => !self.has_selected_citizen(),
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
        state.handle_click(x, y, 2);
        assert_eq!(state.hud().command_mode, CommandMode::Select);
        assert!(state.pending_commands.is_empty());
        state.start_garrison_targeting();
        state.cancel_mode();
        assert_eq!(state.hud().command_mode, CommandMode::Select);
        state.start_garrison_targeting();
        state.handle_click(x, y, 0);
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
        state.hover_tile = Some(tile);

        let attacker = state.hud();
        assert_eq!(
            attacker.capital_notices,
            ["Egypt capital secured | Hold for 3:00"]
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
            ["Capital lost | Retake it in 3:00"]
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
        state.handle_click(x, y, 0);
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
        state.handle_click(x, y, 0);
        assert_eq!(
            state.pending_commands.pop(),
            Some(Command::AttackMove {
                units: vec![EntityId(100)],
                target: expected,
            })
        );
        state.start_attack_targeting();
        state.handle_click(x, y, 2);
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
            });

        let (x, y) = state.camera.world_to_screen(center);
        state.handle_click(x, y, 0);
        let hud = state.hud();

        assert_eq!(state.selected, vec![city_id]);
        assert_eq!(hud.selected_label, "City");
        assert_eq!(hud.selected_building, Some(BuildingKind::City));
        assert_eq!(hud.production, Some((UnitKind::Citizen, 37, 1)));
        state.handle_click(x, y, 0);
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
        state.quick_select(QuickSelect::Scout);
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
            (QuickSelect::Scout, EntityId(100)),
            (QuickSelect::Military, EntityId(101)),
            (QuickSelect::Library, EntityId(200)),
            (QuickSelect::City, EntityId(202)),
        ] {
            state.quick_select(target);
            assert_eq!(state.selected, vec![expected]);
        }
    }
}
