use std::collections::VecDeque;

use rise_core::{
    Age, BuildingKind, Command, EntityId, FIXED_SCALE, FactionId, MerchantDeployment, Nation,
    RareKind, RareSite, ResearchProject, Resources, TICKS_PER_SECOND, TechLevels, UnitKind,
    WonderKind, World, ai,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HudState {
    pub(crate) resources: Resources,
    pub(crate) age: Age,
    pub(crate) tech: TechLevels,
    pub(crate) research: Vec<(ResearchProject, Option<u32>)>,
    pub(crate) cities: (usize, usize),
    pub(crate) construction: Option<(BuildingKind, u32)>,
    pub(crate) hovered_rare: Option<RareKind>,
    pub(crate) connected_rares: Vec<RareKind>,
    pub(crate) wonder_points: u16,
    pub(crate) pop_used: u16,
    pub(crate) pop_cap: u16,
    pub(crate) tick: u64,
    pub(crate) selected_count: usize,
    pub(crate) selected_label: String,
    pub(crate) selected_building: Option<BuildingKind>,
    pub(crate) production: Option<(UnitKind, u16, usize)>,
    pub(crate) build_mode: Option<BuildChoice>,
    pub(crate) winner: Option<String>,
    pub(crate) player_won: bool,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            resources: Resources::starting(),
            age: Age::Ancient,
            tech: TechLevels::default(),
            research: Vec::new(),
            cities: (0, 0),
            construction: None,
            hovered_rare: None,
            connected_rares: Vec::new(),
            wonder_points: 0,
            pop_used: 0,
            pop_cap: 0,
            tick: 0,
            selected_count: 0,
            selected_label: "None".into(),
            selected_building: None,
            production: None,
            build_mode: None,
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
    pub(crate) pending_commands: Vec<Command>,
    pub(crate) committed_turns: VecDeque<TurnBatch>,
    pub(crate) sub_tick: u64,
    next_submit_turn: u64,
    pub(crate) build_mode: Option<BuildChoice>,
    pub(crate) hover_tile: Option<(i32, i32)>,
    pub(crate) select_rect: Option<SelectRect>,
}

impl MatchState {
    pub(crate) fn hud(&self) -> HudState {
        let Some(f) = self.world.factions.get(&self.local_faction) else {
            return HudState::default();
        };
        let selected_building = self.selected_building();
        let production = selected_building.and_then(|building| {
            let front = building.queue.front()?;
            Some((front.kind, front.ticks_left, building.queue.len()))
        });
        let winner = self
            .world
            .winner
            .and_then(|w| self.world.factions.get(&w).map(|f| f.name.clone()));
        let mut connected_rares: Vec<_> = self.world.connected_rares(self.local_faction).collect();
        connected_rares.sort_unstable();
        connected_rares.dedup();
        HudState {
            resources: f.resources,
            age: f.age,
            tech: f.tech,
            research: self.world.research_jobs(self.local_faction).collect(),
            cities: (
                self.world.city_count(self.local_faction),
                self.world.city_limit(self.local_faction),
            ),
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
            selected_label: self.selection_label(f.age),
            selected_building: selected_building.map(|b| b.kind),
            production,
            build_mode: self.build_mode,
            winner,
            player_won: self.world.winner == Some(self.local_faction),
        }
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
            pending_commands: Vec::new(),
            committed_turns: VecDeque::new(),
            sub_tick: 0,
            next_submit_turn: 0,
            build_mode: None,
            hover_tile: None,
            select_rect: None,
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn overlay(&self) -> RenderOverlay {
        let placement = self.build_mode.zip(self.hover_tile).map(|(choice, tile)| {
            let kind = choice.building_kind();
            let valid = self.placement_command(choice, tile).is_some();
            PlacementGhost { kind, tile, valid }
        });
        RenderOverlay {
            viewer: self.local_faction,
            select_rect: self.select_rect,
            placement,
        }
    }

    pub(crate) fn handle_hover(&mut self, x: f32, y: f32) {
        let pos = self.camera.screen_to_world(x, y);
        self.hover_tile = Some(pos.to_tile());
    }

    pub(crate) fn handle_box_select(&mut self, rect: SelectRect) {
        self.select_rect = None;
        self.build_mode = None;
        let units: Vec<EntityId> = self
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
        self.selected = units;
    }

    pub(crate) fn handle_click(&mut self, x: f32, y: f32, button: u8) {
        if button == 0
            && let Some((tx, ty)) =
                self.camera
                    .minimap_hit_test(x, y, self.world.map.width, self.world.map.height)
        {
            self.camera.focus_tile(tx, ty);
            return;
        }
        let world_pos = self.camera.screen_to_world(x, y);
        if button == 2 {
            if self.build_mode.take().is_some() {
                return;
            }
            self.issue_context_order(world_pos);
            return;
        }
        if button == 0 {
            if let Some(choice) = self.build_mode {
                let tile = world_pos.to_tile();
                if let Some(cmd) = self.placement_command(choice, tile) {
                    self.pending_commands.push(cmd);
                    self.build_mode = None;
                }
                return;
            }
            self.select_near(world_pos);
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

    fn select_near(&mut self, pos: rise_core::Vec2) {
        let hit_building = self
            .world
            .buildings
            .values()
            .filter(|building| building.owner == self.local_faction)
            .filter(|building| {
                let half = FIXED_SCALE * building.kind.spec().footprint / 2;
                let dx = pos.x - building.center().x;
                let dy = pos.y - building.center().y;
                (dx - dy).abs() <= half && (-3 * half..=half).contains(&(dx + dy))
            })
            .min_by_key(|building| building.center().distance_sq(pos))
            .map(|building| building.id);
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
        if let Some(target) = self.find_enemy_target(pos, pick_radius) {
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

    fn find_enemy_target(&self, pos: rise_core::Vec2, radius: i32) -> Option<EntityId> {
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
                    && self.world.visibility_at(
                        self.local_faction,
                        building.tile.0,
                        building.tile.1,
                    ) != rise_core::Visibility::Unexplored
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
        self.selected.retain(|id| {
            self.world.units.contains_key(id) || self.world.buildings.contains_key(id)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
