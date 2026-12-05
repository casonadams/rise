use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use async_channel::{Receiver, Sender};
use nsh_core::prelude::*;
use rise_core::{
    Age, BuildingKind, Command, EntityId, FIXED_SCALE, FactionId, Resources, Rng, TICKS_PER_SECOND,
    UnitKind, World, ai,
};
use rise_net::RoomCode;
use rise_net::transport::{PkarrDirectory, claim_code, join_room, keep_published, quic_config};
use rise_render::IsoCamera;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Screen {
    Home,
    Playing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HudState {
    pub(crate) resources: Resources,
    pub(crate) age: Age,
    pub(crate) pop_used: u16,
    pub(crate) pop_cap: u16,
    pub(crate) tick: u64,
    pub(crate) selected_count: usize,
    pub(crate) selected_label: String,
    pub(crate) winner: Option<String>,
}

impl Default for HudState {
    fn default() -> Self {
        Self {
            resources: Resources::starting(),
            age: Age::Ancient,
            pop_used: 0,
            pop_cap: 0,
            tick: 0,
            selected_count: 0,
            selected_label: "None".into(),
            winner: None,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Action {
    StartSolo { name: String },
    HostOnline { name: String },
    JoinOnline { name: String, code: RoomCode },
    Leave,
    Click { x: f32, y: f32, button: u8 },
    Pan { dx: f32, dy: f32 },
    Zoom { delta: f32 },
    QueueTrain(UnitKind),
    QuickBuild(BuildingKind),
    AdvanceAge,
}

struct MatchState {
    world: World,
    local_faction: FactionId,
    ai_factions: Vec<FactionId>,
    camera: IsoCamera,
    selected: Vec<EntityId>,
    pending_commands: Vec<Command>,
}

impl MatchState {
    fn new(seed: u64, player_name: &str) -> Self {
        let world = World::new_skirmish(seed, &[player_name, "Rival Empire"]);
        let mut camera = IsoCamera::new(1280.0, 720.0);
        if let Some(city) = world
            .buildings
            .values()
            .find(|b| b.owner == FactionId(0) && b.kind == BuildingKind::City)
        {
            camera.focus_tile(city.tile.0, city.tile.1);
        }
        Self {
            world,
            local_faction: FactionId(0),
            ai_factions: vec![FactionId(1)],
            camera,
            selected: Vec::new(),
            pending_commands: Vec::new(),
        }
    }

    fn hud(&self) -> HudState {
        let f = &self.world.factions[&self.local_faction];
        let selected_label = self
            .selected
            .first()
            .and_then(|id| {
                self.world
                    .units
                    .get(id)
                    .map(|u| u.kind.spec().label.to_owned())
                    .or_else(|| {
                        self.world
                            .buildings
                            .get(id)
                            .map(|b| b.kind.spec().label.to_owned())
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
            pop_used: self.world.population_used(self.local_faction),
            pop_cap: self.world.population_cap(self.local_faction),
            tick: self.world.tick.0,
            selected_count: self.selected.len(),
            selected_label,
            winner,
        }
    }

    fn handle_click(&mut self, x: f32, y: f32, button: u8) {
        let world_pos = self.camera.screen_to_world(x, y);
        if button == 0 {
            self.select_near(world_pos);
        } else if button == 2 {
            self.issue_context_order(world_pos);
        }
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
            return;
        }
        let pick_radius = FIXED_SCALE * 2;
        if let Some(enemy_unit) = self
            .world
            .units
            .values()
            .filter(|u| u.owner != self.local_faction && u.pos.distance(pos) <= pick_radius)
            .min_by_key(|u| u.pos.distance_sq(pos))
        {
            self.pending_commands.push(Command::Attack {
                units,
                target: enemy_unit.id,
            });
            return;
        }
        if let Some(enemy_building) = self
            .world
            .buildings
            .values()
            .filter(|b| b.owner != self.local_faction && b.center().distance(pos) <= pick_radius)
            .min_by_key(|b| b.center().distance_sq(pos))
        {
            self.pending_commands.push(Command::Attack {
                units,
                target: enemy_building.id,
            });
            return;
        }
        if let Some(node) = self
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

    fn queue_train(&mut self, kind: UnitKind) {
        let producer = self
            .world
            .buildings
            .values()
            .find(|b| b.owner == self.local_faction && b.kind.can_train(kind))
            .map(|b| b.id);
        if let Some(building) = producer {
            self.pending_commands
                .push(Command::Train { building, kind });
        }
    }

    fn quick_build(&mut self, kind: BuildingKind) {
        let Some(city) = self
            .world
            .buildings
            .values()
            .find(|b| b.owner == self.local_faction && b.kind == BuildingKind::City)
        else {
            return;
        };
        let offsets = [
            (3, 0),
            (-3, 0),
            (0, 3),
            (0, -3),
            (3, 3),
            (-3, 3),
            (3, -3),
            (-3, -3),
            (5, 0),
            (0, 5),
        ];
        for (dx, dy) in offsets {
            let tile = (city.tile.0 + dx, city.tile.1 + dy);
            if self
                .world
                .can_place_building(self.local_faction, kind, tile)
            {
                self.pending_commands.push(Command::Build { kind, tile });
                return;
            }
        }
    }

    fn tick(&mut self) {
        let mut all_cmds: Vec<(FactionId, Command)> = self
            .pending_commands
            .drain(..)
            .map(|c| (self.local_faction, c))
            .collect();
        for &ai_fid in &self.ai_factions {
            for cmd in ai::decide_commands(&self.world, ai_fid) {
                all_cmds.push((ai_fid, cmd));
            }
        }
        self.world.step(&all_cmds);
        self.selected.retain(|id| {
            self.world.units.contains_key(id) || self.world.buildings.contains_key(id)
        });
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Controller {
    pub(crate) screen: Signal<Screen>,
    pub(crate) hud: Signal<HudState>,
    pub(crate) room_code: Signal<Option<RoomCode>>,
    pub(crate) notice: Signal<Option<String>>,
    tx: Stored<Sender<Action>>,
}

impl Controller {
    pub(crate) fn start() -> Self {
        let (tx, rx) = async_channel::unbounded();
        let ctrl = Self {
            screen: signal(Screen::Home),
            hud: signal(HudState::default()),
            room_code: signal(None),
            notice: signal(None),
            tx: stored(tx),
        };
        spawn(run_loop(ctrl, rx));
        ctrl
    }

    pub(crate) fn dispatch(&self, action: Action) {
        self.tx.with(|sender| {
            let _ = sender.try_send(action);
        });
    }
}

async fn run_loop(ctrl: Controller, rx: Receiver<Action>) {
    let state: Rc<RefCell<Option<MatchState>>> = Rc::new(RefCell::new(None));
    let tick_ms = 1000 / u64::from(TICKS_PER_SECOND);
    let mut step_counter = 0u64;

    loop {
        while let Ok(action) = rx.try_recv() {
            handle_action(ctrl, &state, action).await;
        }

        if let Some(match_state) = state.borrow_mut().as_mut() {
            match_state.tick();
            render_web(match_state);
            step_counter += 1;
            if step_counter.is_multiple_of(4) {
                ctrl.hud.set(match_state.hud());
            }
        }

        n0_future::time::sleep(Duration::from_millis(tick_ms)).await;
    }
}

async fn handle_action(ctrl: Controller, state: &Rc<RefCell<Option<MatchState>>>, action: Action) {
    match action {
        Action::StartSolo { name } => {
            let seed = crate::identity::random_u64().unwrap_or(42);
            start_match(ctrl, state, seed, &name, None, None);
        }
        Action::HostOnline { name } => {
            ctrl.notice.set(Some("Starting iroh room...".into()));
            match host_iroh_room().await {
                Ok(code) => {
                    let seed = crate::identity::random_u64().unwrap_or(42);
                    start_match(
                        ctrl,
                        state,
                        seed,
                        &name,
                        Some(code),
                        Some(format!("Room {code} live via iroh")),
                    );
                }
                Err(err) => ctrl.notice.set(Some(err)),
            }
        }
        Action::JoinOnline { name, code } => {
            ctrl.notice.set(Some(format!("Joining {code} via iroh...")));
            match join_iroh_room(code, name.clone()).await {
                Ok(()) => start_match(
                    ctrl,
                    state,
                    42,
                    &name,
                    Some(code),
                    Some(format!("Connected to room {code}")),
                ),
                Err(err) => ctrl.notice.set(Some(err)),
            }
        }
        Action::Leave => {
            *state.borrow_mut() = None;
            ctrl.room_code.set(None);
            ctrl.screen.set(Screen::Home);
        }
        Action::Click { .. }
        | Action::Pan { .. }
        | Action::Zoom { .. }
        | Action::QueueTrain(_)
        | Action::QuickBuild(_)
        | Action::AdvanceAge => {
            if let Some(m) = state.borrow_mut().as_mut() {
                apply_match_action(ctrl, m, &action);
            }
        }
    }
}

fn start_match(
    ctrl: Controller,
    state: &Rc<RefCell<Option<MatchState>>>,
    seed: u64,
    name: &str,
    room_code: Option<RoomCode>,
    notice: Option<String>,
) {
    let m = MatchState::new(seed, name);
    ctrl.hud.set(m.hud());
    ctrl.room_code.set(room_code);
    ctrl.notice.set(notice);
    *state.borrow_mut() = Some(m);
    ctrl.screen.set(Screen::Playing);
}

fn apply_match_action(ctrl: Controller, m: &mut MatchState, action: &Action) {
    match action {
        Action::Click { x, y, button } => {
            m.handle_click(*x, *y, *button);
            ctrl.hud.set(m.hud());
        }
        Action::Pan { dx, dy } => m.camera.pan_screen(*dx, *dy),
        Action::Zoom { delta } => {
            let factor = if *delta < 0.0 { 1.1 } else { 0.9 };
            m.camera.zoom_by(factor);
        }
        Action::QueueTrain(kind) => m.queue_train(*kind),
        Action::QuickBuild(kind) => m.quick_build(*kind),
        Action::AdvanceAge => m.pending_commands.push(Command::AdvanceAge),
        Action::StartSolo { .. }
        | Action::HostOnline { .. }
        | Action::JoinOnline { .. }
        | Action::Leave => {}
    }
}

async fn host_iroh_room() -> Result<RoomCode, String> {
    let secret = crate::identity::secret_key().map_err(|e| e.to_string())?;
    let endpoint = iroh::Endpoint::builder(iroh::endpoint::presets::N0)
        .secret_key(secret)
        .alpns(vec![rise_net::transport::ALPN.to_vec()])
        .transport_config(quic_config())
        .bind()
        .await
        .map_err(|e| format!("iroh bind failed: {e}"))?;
    let directory = PkarrDirectory::new(&endpoint).map_err(|e| e.to_string())?;
    let mut rng = Rng::from_seed(crate::identity::random_u64().unwrap_or(1));
    let code = claim_code(&directory, &mut rng, endpoint.id())
        .await
        .map_err(|e| e.to_string())?;
    let host_id = endpoint.id();
    n0_future::task::spawn(async move {
        let _keep_endpoint = endpoint;
        keep_published(&directory, code, host_id, |_| {}).await;
    });
    Ok(code)
}

async fn join_iroh_room(code: RoomCode, name: String) -> Result<(), String> {
    let secret = crate::identity::secret_key().map_err(|e| e.to_string())?;
    let endpoint = iroh::Endpoint::builder(iroh::endpoint::presets::N0)
        .secret_key(secret)
        .transport_config(quic_config())
        .bind()
        .await
        .map_err(|e| format!("iroh bind failed: {e}"))?;
    let directory = PkarrDirectory::new(&endpoint).map_err(|e| e.to_string())?;
    let _link = join_room(&endpoint, &directory, code, name)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn render_web(state: &mut MatchState) {
    use rise_render::canvas2d::Canvas2dRenderer;
    if let Some(renderer) = Canvas2dRenderer::attach("rise-viewport") {
        renderer.sync_size(&mut state.camera);
        renderer.render(&state.world, &state.camera, &state.selected);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn render_web(_state: &mut MatchState) {}
