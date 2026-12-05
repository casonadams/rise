use std::collections::VecDeque;

use rise_core::{
    Age, BuildingKind, Command, EntityId, FIXED_SCALE, FactionId, Nation, ResearchProject,
    Resources, TechLevels, UnitKind, WonderKind, World, ai,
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
    pub(crate) wonder_points: u16,
    pub(crate) pop_used: u16,
    pub(crate) pop_cap: u16,
    pub(crate) tick: u64,
    pub(crate) selected_count: usize,
    pub(crate) selected_label: String,
    pub(crate) build_mode: Option<BuildChoice>,
    pub(crate) winner: Option<String>,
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
            wonder_points: 0,
            pop_used: 0,
            pop_cap: 0,
            tick: 0,
            selected_count: 0,
            selected_label: "None".into(),
            build_mode: None,
            winner: None,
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
    pub(crate) next_submit_turn: u64,
    pub(crate) build_mode: Option<BuildChoice>,
    pub(crate) hover_tile: Option<(i32, i32)>,
    pub(crate) select_rect: Option<SelectRect>,
}

impl MatchState {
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

    pub(crate) fn hud(&self) -> HudState {
        let Some(f) = self.world.factions.get(&self.local_faction) else {
            return HudState::default();
        };
        let selected_label = self
            .selected
            .first()
            .and_then(|id| {
                self.world
                    .units
                    .get(id)
                    .map(|u| u.kind.era_label(f.age).to_owned())
                    .or_else(|| {
                        self.world.buildings.get(id).map(|b| {
                            b.wonder
                                .map_or(b.kind.spec().label, |w| w.spec().label)
                                .to_owned()
                        })
                    })
            })
            .unwrap_or_else(|| "None".into());
        let winner = self
            .world
            .winner
            .and_then(|w| self.world.factions.get(&w).map(|f| f.name.clone()));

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
            wonder_points: self.world.wonder_points(self.local_faction),
            pop_used: self.world.population_used(self.local_faction),
            pop_cap: self.world.population_cap(self.local_faction),
            tick: self.world.tick.0,
            selected_count: self.selected.len(),
            selected_label,
            build_mode: self.build_mode,
            winner,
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
        let pick_radius = FIXED_SCALE + 400;
        let hit_unit = self
            .world
            .units
            .values()
            .filter(|u| u.owner == self.local_faction && u.pos.distance(pos) <= pick_radius)
            .min_by_key(|u| u.pos.distance_sq(pos))
            .map(|u| u.id);

        if let Some(id) = hit_unit {
            self.selected = vec![id];
            return;
        }
        let hit_building = self
            .world
            .buildings
            .values()
            .filter(|b| {
                b.owner == self.local_faction && b.center().distance(pos) <= FIXED_SCALE * 2
            })
            .min_by_key(|b| b.center().distance_sq(pos))
            .map(|b| b.id);

        self.selected = hit_building.into_iter().collect();
    }

    fn issue_context_order(&mut self, pos: rise_core::Vec2) {
        let units: Vec<EntityId> = self
            .selected
            .iter()
            .copied()
            .filter(|id| self.world.units.contains_key(id))
            .collect();
        if units.is_empty() {
            if let Some(&building) = self
                .selected
                .first()
                .filter(|id| self.world.buildings.contains_key(id))
            {
                self.pending_commands.push(Command::SetRally {
                    building,
                    target: pos,
                });
            }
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

    fn find_enemy_target(&self, pos: rise_core::Vec2, radius: i32) -> Option<EntityId> {
        let enemy_unit = self
            .world
            .units
            .values()
            .filter(|u| u.owner != self.local_faction && u.pos.distance(pos) <= radius)
            .min_by_key(|u| u.pos.distance_sq(pos))
            .map(|u| u.id);
        if enemy_unit.is_some() {
            return enemy_unit;
        }
        self.world
            .buildings
            .values()
            .filter(|b| b.owner != self.local_faction && b.center().distance(pos) <= radius)
            .min_by_key(|b| b.center().distance_sq(pos))
            .map(|b| b.id)
    }

    pub(crate) fn queue_train(&mut self, kind: UnitKind) {
        let can_train =
            |b: &&rise_core::Building| b.owner == self.local_faction && b.kind.can_train(kind);
        let producer = self
            .selected
            .iter()
            .filter_map(|id| self.world.buildings.get(id))
            .find(can_train)
            .or_else(|| self.world.buildings.values().find(can_train))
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
