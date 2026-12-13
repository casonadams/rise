mod audio;
mod clock;
mod crown;
use audio::Cue;
pub(crate) use audio::{Audio, Track};
pub(crate) use crown::{CrownAction, reason as campaign_problem};
mod feedback;
pub(crate) use feedback::problem as action_problem;
mod guidance;
pub(crate) use guidance::Guidance;
mod ledger;
mod options;
pub(crate) use options::{Options, Setting};
mod replay;
mod session;
pub(crate) use clock::Speed;
use n0_future::time::Instant;
pub(crate) use replay::{Progress, ReplayAction};
pub(crate) use session::{Control, Panel};

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use async_channel::{Receiver, Sender};
use nsh_core::prelude::*;
use rise_core::{
    Command, Exchange, ManagementOrder, ResearchOrder, ResearchProject, TICKS_PER_SECOND, UnitKind,
};
use rise_net::{Lobby, LobbyChange, RoomCode, RoomRules};
use rise_render::SelectRect;
#[cfg(target_arch = "wasm32")]
use rise_render::canvas2d::Canvas2dRenderer;

use crate::match_state::{BuildChoice, ClickKind, HudState, MatchState, QuickSelect, SaveSlot};
use crate::net_session::{
    NetUpdate, SessionMode, bind_guest, bind_host, public_lobby, refresh_public_room,
};
use crate::skirmish::SoloSetup;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Screen {
    Home,
    Crown,
    Lobby,
    Playing,
    Replay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Solo {
    Skirmish(SoloSetup),
    FreePlay(crate::skirmish::FreePlay),
    Campaign(rise_core::sim::Chapter),
}

#[derive(Clone, Debug)]
pub(crate) enum Action {
    Replay(ReplayAction),
    Crown(CrownAction),
    StartSolo {
        name: String,
        setup: Solo,
    },
    HostOnline {
        name: String,
        setup: SoloSetup,
    },
    JoinOnline {
        name: String,
        code: RoomCode,
        nation: rise_core::Nation,
    },
    Configure(LobbyChange),
    AddAi,
    StartLobbyMatch,
    Leave,
    Session(Control),
    Click {
        x: f32,
        y: f32,
        kind: ClickKind,
    },
    Hover {
        x: f32,
        y: f32,
    },
    BoxSelect(SelectRect),
    QuickSelect(QuickSelect),
    Tactical(TacticalAction),
    Camera(CameraAction),
    QueueTrain(UnitKind),
    StartBuild(BuildChoice),
    Research(ResearchOrder),
    AdvanceAge,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum CameraAction {
    Labels(rise_render::sites::SiteLabels),
    Map(rise_render::MapMode),
    ClearHover,
    Preview(SelectRect),
    Face(SelectRect, rise_core::sim::Queueing),
    Drag { rect: SelectRect, dx: f32, dy: f32 },
    ClearDrag,
    Pinch { cursor: (f32, f32), factor: f32 },
    FocusAlert,
    FocusObjective,
    FocusSite(rise_core::BuildingKind),
    Pan { dx: f32, dy: f32 },
    Zoom { cursor: (f32, f32), delta: f32 },
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum GroupAction {
    Assign(usize),
    Recall(usize),
}

impl GroupAction {
    fn apply(self, state: &mut MatchState) {
        match self {
            Self::Assign(slot) => state.assign_group(slot),
            Self::Recall(slot) => state.recall_group(slot),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum TradeAction {
    Exchange(Exchange),
    Route(rise_core::sim::RouteOrder),
}

impl TradeAction {
    fn apply(self, state: &mut MatchState) {
        match self {
            Self::Exchange(order) => state
                .pending_commands
                .push(Command::Manage(ManagementOrder::Trade(order))),
            Self::Route(plan) => state.confirm_route(plan),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum TacticalAction {
    SelectKind(UnitKind),
    Staff(rise_core::Staffing),
    Group(GroupAction),
    Direct(crate::match_state::FieldOrder),
    March(crate::match_state::MarchInput),
    StartGarrison,
    TownBell,
    Stop,
    Production(crate::match_state::ProductionAction),
    CancelResearch(ResearchProject),
    Trade(TradeAction),
    Dispatch(rise_core::sim::AirService),
    Answer(rise_core::sim::RequestId),
    Cancel,
}

#[derive(Clone, Copy)]
pub(crate) struct Controller {
    pub(crate) screen: Signal<Screen>,
    pub(crate) reign: Signal<Option<Rc<rise_core::crown::Reign>>>,
    pub(crate) panel: Signal<Panel>,
    pub(crate) paused: Signal<bool>,
    pub(crate) speed: Signal<Speed>,
    pub(crate) audio: Signal<Audio>,
    pub(crate) guidance: Signal<Guidance>,
    pub(crate) objective: Signal<Option<rise_core::sim::Victory>>,
    pub(crate) options: Signal<Options>,
    pub(crate) hud: Signal<HudState>,
    pub(crate) progress: Signal<Option<Progress>>,
    pub(crate) ledger: Signal<crate::match_state::ledger::Ledger>,
    pub(crate) lobby: Signal<Lobby>,
    pub(crate) is_host: Signal<bool>,
    pub(crate) room_code: Signal<Option<RoomCode>>,
    pub(crate) notice: Signal<Option<String>>,
    pub(crate) hint: Signal<Option<String>>,
    tx: Stored<Sender<Action>>,
}

impl Controller {
    fn update_lobby(self, update: Option<Lobby>) {
        if let Some(lobby) = update {
            self.lobby.set(lobby);
        }
    }

    pub(crate) fn start() -> Self {
        let (ctrl, rx) = Self::with_action_channel();
        spawn(run_loop(ctrl, rx));
        ctrl
    }

    fn with_action_channel() -> (Self, Receiver<Action>) {
        let (tx, rx) = async_channel::unbounded();
        let (options, warning) = match Options::load() {
            Ok(options) => (options, None),
            Err(warning) => (Options::default(), Some(warning.to_string())),
        };
        (
            Self {
                screen: signal(Screen::Home),
                reign: signal(None),
                panel: signal(Panel::Battlefield),
                paused: signal(false),
                speed: signal(Speed::Normal),
                audio: signal(Audio::load()),
                guidance: signal(Guidance::load()),
                objective: signal(None),
                hud: signal(HudState::default()),
                progress: signal(None),
                ledger: signal(crate::match_state::ledger::Ledger::default()),
                lobby: signal(Lobby::default()),
                is_host: signal(false),
                room_code: signal(None),
                notice: signal(warning),
                options: signal(options),
                hint: signal(None),
                tx: stored(tx),
            },
            rx,
        )
    }

    #[cfg(test)]
    pub(crate) fn for_ui_test() -> (Self, Receiver<Action>) {
        Self::with_action_channel()
    }

    pub(crate) fn dispatch(&self, action: Action) {
        self.tx.with(|sender| {
            if sender.try_send(action).is_err() {
                self.notice.set(Some(
                    "The game loop has stopped. Reload to resume your last save.".into(),
                ));
            }
        });
    }
}

struct Runtime {
    replay: Option<replay::ReplaySession>,
    session: SessionMode,
    match_state: Option<MatchState>,
    #[cfg(target_arch = "wasm32")]
    renderer: Option<Canvas2dRenderer>,
}

async fn run_loop(ctrl: Controller, rx: Receiver<Action>) {
    let rt = Rc::new(RefCell::new(Runtime {
        replay: None,
        session: SessionMode::Solo,
        match_state: None,
        #[cfg(target_arch = "wasm32")]
        renderer: None,
    }));
    let mut last_frame = Instant::now();
    let mut clock = clock::Clock::default();
    let mut last_refresh = Instant::now();
    loop {
        let frame = Instant::now();
        let elapsed = frame.saturating_duration_since(last_frame);
        last_frame = frame;
        let mut dirty = false;
        while let Ok(action) = rx.try_recv() {
            handle_action(ctrl, &rt, action).await;
            dirty = true;
        }
        poll_network(ctrl, &rt);
        let running = game_speed(ctrl, &rt.borrow().session);
        let steps = clock.advance(elapsed, running);
        if running.is_some() || dirty || last_refresh.elapsed() >= Duration::from_millis(220) {
            last_refresh = Instant::now();
            advance_simulation(ctrl, &rt, steps, clock.phase(running));
        }
        if running.is_some()
            && (ctrl.screen.get() == Screen::Replay
                || matches!(rt.borrow().session, SessionMode::Solo))
        {
            next_frame().await;
            continue;
        }
        let hz = if running.is_some() || dirty { 60 } else { 30 };
        let delay = (Duration::from_secs(1) / hz)
            .saturating_sub(frame.elapsed())
            .max(Duration::from_millis(1));
        n0_future::time::sleep(delay).await;
    }
}

fn game_speed(ctrl: Controller, session: &SessionMode) -> Option<Speed> {
    if ctrl.screen.get() == Screen::Replay {
        return replay::speed(ctrl);
    }
    if ctrl.screen.get() != Screen::Playing || ctrl.hud.with(|h| h.winner.is_some()) {
        return None;
    }
    ctrl.running(session)
}

fn poll_network(ctrl: Controller, rt: &Rc<RefCell<Runtime>>) {
    if ctrl.screen.get() == Screen::Replay {
        return;
    }
    let updates = {
        let mut guard = rt.borrow_mut();
        let Runtime {
            session,
            match_state,
            ..
        } = &mut *guard;
        session.poll(match_state.as_ref())
    };
    apply_net_updates(ctrl, rt, updates);
}

fn advance_simulation(ctrl: Controller, rt: &Rc<RefCell<Runtime>>, steps: u32, phase: f32) {
    if ctrl.screen.get() == Screen::Replay {
        return replay::advance(ctrl, &mut rt.borrow_mut(), steps, phase);
    }
    let mut updates = Vec::new();
    {
        let runtime = &mut *rt.borrow_mut();
        let Some(m) = runtime.match_state.as_mut() else {
            return;
        };
        let before = m.world.tick.0;
        if matches!(runtime.session, SessionMode::Solo) {
            step_solo(ctrl, m, steps);
        } else {
            updates = step_online(&mut runtime.session, m, steps);
        }
        m.battle
            .interpolate(if m.world.winner.is_some() { 1. } else { phase });
        #[cfg(target_arch = "wasm32")]
        render_web(m, &mut runtime.renderer, ctrl.options.get());
        let ended = ctrl.hud.with(|h| {
            h.winner.is_none() && m.world.winner.is_some()
                || !h.standings.defeated
                    && m.world
                        .factions
                        .get(&m.local_faction)
                        .is_some_and(|f| f.defeated)
        });
        if before / 4 != m.world.tick.0 / 4 || ended {
            ctrl.report(m);
            ctrl.refresh_ledger(m);
        }
        if ended {
            finish_match(ctrl, m);
        }
    }
    apply_net_updates(ctrl, rt, updates);
}

fn finish_match(ctrl: Controller, m: &MatchState) {
    if let Some(replay) = m.replay()
        && let Err(error) = replay.write()
    {
        ctrl.notice.set(Some(error.into()));
    }
    if m.world.winner == Some(m.local_faction)
        && let Some(chapter) = m.world.chapter()
        && let Err(error) = crate::campaign::record(chapter, m.world.tick.0)
    {
        ctrl.notice.set(Some(error.into()));
    }
    if let Err(error) = crown::save_outcome(m) {
        ctrl.notice.set(Some(error.into()));
    }
    ctrl.hint.set(None);
    ctrl.panel.set(Panel::Standings);
}

fn step_solo(ctrl: Controller, m: &mut MatchState, steps: u32) {
    let before = m.world.tick.0;
    for _ in 0..steps {
        m.tick_solo();
    }
    let interval = u64::from(30 * TICKS_PER_SECOND);
    if before / interval != m.world.tick.0 / interval
        && m.world.winner.is_none()
        && let Err(err) = SaveSlot::Automatic.write(m)
    {
        ctrl.notice.set(Some(err.into()));
    }
}

fn step_online(session: &mut SessionMode, m: &mut MatchState, steps: u32) -> Vec<NetUpdate> {
    let mut updates = Vec::new();
    for _ in 0..steps {
        if let Some(turn) = m.take_submission_turn() {
            let cmds = std::mem::take(&mut m.pending_commands);
            let checksum = (turn > 0 && turn.is_multiple_of(5)).then(|| m.world.checksum());
            updates.extend(session.submit_turn(turn, cmds, checksum, &m.world));
        }
        if !m.tick_lockstep() {
            break;
        }
    }
    updates
}

fn apply_net_updates(ctrl: Controller, rt: &Rc<RefCell<Runtime>>, updates: Vec<NetUpdate>) {
    for update in updates {
        match update {
            NetUpdate::Lobby(lobby) => ctrl.lobby.set(lobby),
            NetUpdate::MatchStarted {
                seed,
                lobby,
                local_faction,
            } => {
                ctrl.reset_controls();
                let m = MatchState::online(seed, &lobby, local_faction);
                ctrl.hud.set(m.hud());
                ctrl.lobby.set(lobby);
                rt.borrow_mut().match_state = Some(m);
                ctrl.screen.set(Screen::Playing);
            }
            NetUpdate::TurnCommitted(batch) => {
                if let Some(m) = rt.borrow_mut().match_state.as_mut() {
                    m.committed_turns.push_back(batch);
                }
            }
            NetUpdate::Resync(world) => {
                if let Some(m) = rt.borrow_mut().match_state.as_mut() {
                    m.resync_world(*world);
                }
            }
            NetUpdate::Notice(msg) => ctrl.notice.set(Some(msg)),
            NetUpdate::Closed(reason) => {
                reset_to_home(ctrl, rt, Some(reason));
            }
        }
    }
}

async fn handle_action(ctrl: Controller, rt: &Rc<RefCell<Runtime>>, action: Action) {
    if ctrl.screen.get() == Screen::Replay {
        return replay::inspect(ctrl, &mut rt.borrow_mut(), &action);
    }
    match action {
        Action::Replay(order) => replay::handle(ctrl, &mut rt.borrow_mut(), order),
        Action::Crown(order) => crown::handle(ctrl, rt, order),
        Action::StartSolo { name, setup } => start_solo(ctrl, rt, &name, setup),
        Action::HostOnline { name, setup } => start_host_lobby(ctrl, rt, name, setup).await,
        Action::JoinOnline { name, code, nation } => {
            start_guest_lobby(ctrl, rt, name, code, nation).await
        }
        Action::Configure(change) => ctrl.update_lobby(rt.borrow_mut().session.configure(change)),
        Action::AddAi => ctrl.update_lobby(rt.borrow_mut().session.add_ai()),
        Action::StartLobbyMatch => begin_match(ctrl, rt),
        Action::Leave => reset_to_home(ctrl, rt, None),
        Action::Session(control) => session::handle(ctrl, rt, control),
        other @ (Action::Click { .. }
        | Action::Hover { .. }
        | Action::BoxSelect(_)
        | Action::QuickSelect(_)
        | Action::Tactical(_)
        | Action::Camera(_)
        | Action::QueueTrain(_)
        | Action::StartBuild(_)
        | Action::Research(_)
        | Action::AdvanceAge) => {
            if let Some(m) = rt.borrow_mut().match_state.as_mut() {
                apply_match_action(ctrl, m, &other);
            }
        }
    }
}

fn start_solo(ctrl: Controller, rt: &Rc<RefCell<Runtime>>, name: &str, setup: Solo) {
    let setup = match setup {
        Solo::Campaign(chapter) => {
            enter_solo(ctrl, rt, MatchState::campaign(chapter, name));
            return;
        }
        Solo::FreePlay(plan) => {
            enter_solo(ctrl, rt, MatchState::free_play(plan, name));
            return;
        }
        Solo::Skirmish(s) => s,
    };
    let map = match setup.map.map_or_else(crate::skirmish::MapNumber::roll, Ok) {
        Ok(map) => map,
        Err(e) => {
            ctrl.notice.set(Some(e.to_string()));
            return;
        }
    };
    enter_solo(ctrl, rt, MatchState::skirmish(map.seed(), name, setup));
    if let Err(warning) = setup.save(map) {
        ctrl.notice.set(Some(warning.into()));
    }
}

fn enter_solo(ctrl: Controller, rt: &Rc<RefCell<Runtime>>, m: MatchState) {
    ctrl.reset_controls();
    ctrl.hud.set(m.hud());
    ctrl.room_code.set(None);
    ctrl.is_host.set(false);
    ctrl.notice.set(None);
    let mut guard = rt.borrow_mut();
    guard.session = SessionMode::Solo;
    guard.match_state = Some(m);
    ctrl.screen.set(Screen::Playing);
}

fn begin_match(ctrl: Controller, rt: &Rc<RefCell<Runtime>>) {
    let seed = match crate::identity::random_u64() {
        Ok(seed) => seed,
        Err(err) => {
            ctrl.notice.set(Some(err.to_string()));
            return;
        }
    };
    let update = rt.borrow_mut().session.start_host_match(seed);
    if let Some(update) = update {
        apply_net_updates(ctrl, rt, vec![update]);
    }
}

async fn start_host_lobby(
    ctrl: Controller,
    rt: &Rc<RefCell<Runtime>>,
    name: String,
    setup: SoloSetup,
) {
    ctrl.notice.set(Some("Starting iroh room...".into()));
    let result = bind_host(
        name,
        setup.nation,
        RoomRules {
            settings: setup.settings,
            difficulty: setup.difficulty,
        },
        public_lobby(),
        refresh_public_room,
    )
    .await;
    enter_lobby(ctrl, rt, result);
}

async fn start_guest_lobby(
    ctrl: Controller,
    rt: &Rc<RefCell<Runtime>>,
    name: String,
    code: RoomCode,
    nation: rise_core::Nation,
) {
    ctrl.notice.set(Some(format!("Joining {code} via iroh...")));
    let result = bind_guest(code, name, nation, public_lobby())
        .await
        .map(|session| (code, session));
    enter_lobby(ctrl, rt, result);
}

fn enter_lobby(
    ctrl: Controller,
    rt: &RefCell<Runtime>,
    result: Result<(RoomCode, SessionMode), String>,
) {
    match result {
        Ok((code, session)) => {
            let host = session.is_host();
            ctrl.lobby.set(session.lobby());
            ctrl.is_host.set(host);
            ctrl.room_code.set(Some(code));
            ctrl.notice.set(Some(
                if host {
                    "Waiting for players..."
                } else {
                    "Waiting for host to start..."
                }
                .into(),
            ));
            let mut guard = rt.borrow_mut();
            guard.session = session;
            guard.match_state = None;
            ctrl.screen.set(Screen::Lobby);
        }
        Err(err) => ctrl.notice.set(Some(err)),
    }
}

fn reset_to_home(ctrl: Controller, rt: &Rc<RefCell<Runtime>>, notice: Option<String>) {
    let mut guard = rt.borrow_mut();
    guard.session = SessionMode::Solo;
    guard.match_state = None;
    ctrl.reset_controls();
    #[cfg(target_arch = "wasm32")]
    {
        guard.renderer = None;
    }
    ctrl.room_code.set(None);
    ctrl.is_host.set(false);
    ctrl.lobby.set(Lobby::default());
    ctrl.notice.set(notice);
    ctrl.screen.set(Screen::Home);
}

fn accepts_input(panel: Panel, action: &Action, state: &MatchState) -> bool {
    if panel == Panel::Battlefield {
        return true;
    }
    panel == Panel::Research
        && matches!(
            action,
            Action::Research(ResearchOrder::Library(_))
                | Action::AdvanceAge
                | Action::Tactical(TacticalAction::CancelResearch(_))
        )
        && state.world.winner.is_none()
        && state
            .world
            .factions
            .get(&state.local_faction)
            .is_some_and(|f| !f.defeated)
}

fn planning_solo(ctrl: Controller) -> bool {
    ctrl.room_code.get().is_none() && (ctrl.paused.get() || ctrl.panel.get() == Panel::Research)
}

fn apply_match_action(ctrl: Controller, m: &mut MatchState, action: &Action) {
    if !accepts_input(ctrl.panel.get(), action, m) {
        return;
    }
    if !feedback::allow(ctrl, action) {
        ctrl.play(Cue::Denied);
        return;
    }
    let pending = m.pending_commands.len();
    match *action {
        Action::Hover { x, y } => {
            m.handle_hover(x, y);
            ctrl.hud.update(|hud| m.refresh_hover(hud));
            return;
        }
        Action::Camera(input) => {
            apply_camera(m, input);
            ctrl.hud.update(|hud| m.refresh_hover(hud));
            return;
        }
        Action::Click { x, y, kind } => m.handle_click(x, y, kind),
        Action::BoxSelect(rect) => m.handle_box_select(rect),
        Action::QuickSelect(target) => m.quick_select(target),
        Action::Tactical(action) => apply_tactical_action(m, action),
        Action::QueueTrain(kind) => m.queue_train(kind),
        Action::StartBuild(choice) => m.start_build(choice),
        Action::Research(order) => m.pending_commands.push(Command::Research(order)),
        Action::AdvanceAge => m.pending_commands.push(Command::AdvanceAge),
        Action::Crown(_)
        | Action::Replay(_)
        | Action::StartSolo { .. }
        | Action::HostOnline { .. }
        | Action::JoinOnline { .. }
        | Action::Configure(_)
        | Action::AddAi
        | Action::StartLobbyMatch
        | Action::Session(_)
        | Action::Leave => return,
    }
    ctrl.play(Cue::feedback(m.pending_commands.get(pending)));
    if planning_solo(ctrl) {
        m.plan_solo();
    }
    ctrl.report(m);
}

fn apply_camera(m: &mut MatchState, input: CameraAction) {
    match input {
        CameraAction::Map(mode) => m.show_map(mode),
        CameraAction::Labels(mode) => m.labels = mode,
        CameraAction::ClearHover => m.clear_hover(),
        CameraAction::Preview(rect) => m.preview_box(rect),
        CameraAction::Face(rect, queueing) => m.preview_march = m.directed_march(rect, queueing),
        CameraAction::ClearDrag => {
            m.select_rect = None;
            m.preview_march = None;
        }
        CameraAction::Drag { rect, dx, dy } => m.drag_map(rect, dx, dy),
        CameraAction::Pinch { cursor, factor } => m.camera.zoom_at(cursor, factor.clamp(0.5, 2.)),
        CameraAction::FocusAlert => m.focus_alert(),
        CameraAction::FocusSite(kind) => m.focus_site(kind),
        CameraAction::FocusObjective => m.focus_objective(),
        CameraAction::Pan { dx, dy } => m.camera.pan_screen(dx, dy),
        CameraAction::Zoom { cursor, delta } => m
            .camera
            .zoom_at(cursor, (-delta * 0.0015).clamp(-0.3, 0.3).exp()),
    }
    m.camera.constrain(m.world.map.width, m.world.map.height);
    if let CameraAction::Zoom { cursor, .. } = input {
        m.handle_hover(cursor.0, cursor.1);
    }
}

fn apply_tactical_action(m: &mut MatchState, action: TacticalAction) {
    match action {
        TacticalAction::SelectKind(kind) => m.select_kind(kind),
        TacticalAction::Staff(job) => m
            .pending_commands
            .push(Command::Manage(ManagementOrder::Staff(job))),
        TacticalAction::Group(group) => group.apply(m),
        TacticalAction::Direct(order) => m.field_order(order),
        TacticalAction::March(input) => m.march_input(input),
        TacticalAction::StartGarrison => m.start_garrison_targeting(),
        TacticalAction::TownBell => m.town_bell(),
        TacticalAction::Cancel => m.cancel_mode(),
        TacticalAction::Production(action) => m.production_action(action),
        TacticalAction::CancelResearch(project) => m
            .pending_commands
            .push(Command::Manage(ManagementOrder::CancelResearch(project))),
        TacticalAction::Answer(id) => m.answer_call(id),
        TacticalAction::Dispatch(service) => m.prepare_flight(service),
        TacticalAction::Trade(action) => action.apply(m),
        TacticalAction::Stop => m.stop_selected(),
    }
}

#[cfg(target_arch = "wasm32")]
fn render_web(state: &mut MatchState, renderer: &mut Option<Canvas2dRenderer>, options: Options) {
    if renderer.is_none() {
        *renderer = Canvas2dRenderer::attach("rise-viewport");
    }
    if let Some(renderer) = renderer {
        renderer.set_presentation(options.display);
        renderer.sync_size(&mut state.camera);
        let overlay = state.overlay();
        renderer.render_battle(
            &state.world,
            &state.camera,
            &state.selected,
            overlay,
            &state.battle,
        );
    }
}

#[cfg(test)]
mod tests;
