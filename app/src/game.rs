use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use async_channel::{Receiver, Sender};
use nsh_core::prelude::*;
use rise_core::{Command, Nation, ResearchOrder, TICKS_PER_SECOND, UnitKind};
use rise_net::{RoomCode, SeatInfo};
use rise_render::SelectRect;
#[cfg(target_arch = "wasm32")]
use rise_render::canvas2d::Canvas2dRenderer;

use crate::match_state::{BuildChoice, HudState, MatchState, QuickSelect};
use crate::net_session::{
    NetUpdate, SessionMode, bind_guest, bind_host, public_lobby, refresh_public_room,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Screen {
    Home,
    Lobby,
    Playing,
}

#[derive(Clone, Debug)]
pub(crate) enum Action {
    StartSolo { name: String, nation: Nation },
    HostOnline { name: String },
    JoinOnline { name: String, code: RoomCode },
    AddAi,
    StartLobbyMatch,
    Leave,
    Click { x: f32, y: f32, button: u8 },
    Hover { x: f32, y: f32 },
    BoxPreview(SelectRect),
    BoxSelect(SelectRect),
    QuickSelect(QuickSelect),
    Tactical(TacticalAction),
    Pan { dx: f32, dy: f32 },
    Zoom { delta: f32 },
    QueueTrain(UnitKind),
    StartBuild(BuildChoice),
    Research(ResearchOrder),
    AdvanceAge,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum TacticalAction {
    AssignGroup(usize),
    RecallGroup(usize),
    StartAttack,
    StartGarrison,
    Ungarrison,
    Cancel,
}

#[derive(Clone, Copy)]
pub(crate) struct Controller {
    pub(crate) screen: Signal<Screen>,
    pub(crate) hud: Signal<HudState>,
    pub(crate) seats: Signal<Vec<SeatInfo>>,
    pub(crate) is_host: Signal<bool>,
    pub(crate) room_code: Signal<Option<RoomCode>>,
    pub(crate) notice: Signal<Option<String>>,
    tx: Stored<Sender<Action>>,
}

impl Controller {
    pub(crate) fn start() -> Self {
        let (ctrl, rx) = Self::with_action_channel();
        spawn(run_loop(ctrl, rx));
        ctrl
    }

    fn with_action_channel() -> (Self, Receiver<Action>) {
        let (tx, rx) = async_channel::unbounded();
        (
            Self {
                screen: signal(Screen::Home),
                hud: signal(HudState::default()),
                seats: signal(Vec::new()),
                is_host: signal(false),
                room_code: signal(None),
                notice: signal(None),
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
            let _ = sender.try_send(action);
        });
    }
}

struct Runtime {
    session: SessionMode,
    match_state: Option<MatchState>,
    #[cfg(target_arch = "wasm32")]
    renderer: Option<Canvas2dRenderer>,
}

async fn run_loop(ctrl: Controller, rx: Receiver<Action>) {
    let rt = Rc::new(RefCell::new(Runtime {
        session: SessionMode::Solo,
        match_state: None,
        #[cfg(target_arch = "wasm32")]
        renderer: None,
    }));
    let tick_ms = 1000 / u64::from(TICKS_PER_SECOND);
    let mut step_counter = 0u64;

    loop {
        while let Ok(action) = rx.try_recv() {
            handle_action(ctrl, &rt, action).await;
        }
        poll_network(ctrl, &rt);
        advance_simulation(ctrl, &rt, &mut step_counter);
        n0_future::time::sleep(Duration::from_millis(tick_ms)).await;
    }
}

fn poll_network(ctrl: Controller, rt: &Rc<RefCell<Runtime>>) {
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

fn advance_simulation(ctrl: Controller, rt: &Rc<RefCell<Runtime>>, step_counter: &mut u64) {
    let mut updates = Vec::new();
    {
        let runtime = &mut *rt.borrow_mut();
        let session = &mut runtime.session;
        let Some(m) = runtime.match_state.as_mut() else {
            return;
        };
        if matches!(session, SessionMode::Solo) {
            m.tick_solo();
        } else {
            if let Some(turn) = m.take_submission_turn() {
                let cmds = std::mem::take(&mut m.pending_commands);
                let checksum = (turn > 0 && turn.is_multiple_of(5)).then(|| m.world.checksum());
                updates = session.submit_turn(turn, cmds, checksum, &m.world);
            }
            m.tick_lockstep();
        }
        #[cfg(target_arch = "wasm32")]
        render_web(m, &mut runtime.renderer);
        *step_counter += 1;
        if (*step_counter).is_multiple_of(4) {
            ctrl.hud.set(m.hud());
        }
    }
    apply_net_updates(ctrl, rt, updates);
}

fn apply_net_updates(ctrl: Controller, rt: &Rc<RefCell<Runtime>>, updates: Vec<NetUpdate>) {
    for update in updates {
        match update {
            NetUpdate::LobbySeats(seats) => ctrl.seats.set(seats),
            NetUpdate::MatchStarted {
                seed,
                seats,
                local_faction,
            } => {
                let m = MatchState::from_seats(seed, &seats, local_faction);
                ctrl.hud.set(m.hud());
                ctrl.seats.set(seats);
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
    match action {
        Action::StartSolo { name, nation } => start_solo(ctrl, rt, &name, nation),
        Action::HostOnline { name } => start_host_lobby(ctrl, rt, name).await,
        Action::JoinOnline { name, code } => start_guest_lobby(ctrl, rt, name, code).await,
        Action::AddAi => {
            if let Some(seats) = rt.borrow_mut().session.add_ai() {
                ctrl.seats.set(seats);
            }
        }
        Action::StartLobbyMatch => {
            let seed = crate::identity::random_u64().unwrap_or(42);
            let update = rt.borrow_mut().session.start_host_match(seed);
            if let Some(u) = update {
                apply_net_updates(ctrl, rt, vec![u]);
            }
        }
        Action::Leave => reset_to_home(ctrl, rt, None),
        other @ (Action::Click { .. }
        | Action::Hover { .. }
        | Action::BoxPreview(_)
        | Action::BoxSelect(_)
        | Action::QuickSelect(_)
        | Action::Tactical(_)
        | Action::Pan { .. }
        | Action::Zoom { .. }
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

fn start_solo(ctrl: Controller, rt: &Rc<RefCell<Runtime>>, name: &str, nation: Nation) {
    let seed = crate::identity::random_u64().unwrap_or(42);
    let m = MatchState::solo(seed, name, nation);
    ctrl.hud.set(m.hud());
    ctrl.room_code.set(None);
    ctrl.is_host.set(false);
    ctrl.notice.set(None);
    let mut guard = rt.borrow_mut();
    guard.session = SessionMode::Solo;
    guard.match_state = Some(m);
    ctrl.screen.set(Screen::Playing);
}

async fn start_host_lobby(ctrl: Controller, rt: &Rc<RefCell<Runtime>>, name: String) {
    ctrl.notice.set(Some("Starting iroh room...".into()));
    let result = bind_host(name, public_lobby(), refresh_public_room).await;
    enter_lobby(ctrl, rt, result);
}

async fn start_guest_lobby(
    ctrl: Controller,
    rt: &Rc<RefCell<Runtime>>,
    name: String,
    code: RoomCode,
) {
    ctrl.notice.set(Some(format!("Joining {code} via iroh...")));
    let result = bind_guest(code, name, public_lobby())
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
            ctrl.seats.set(session.seats());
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
    #[cfg(target_arch = "wasm32")]
    {
        guard.renderer = None;
    }
    ctrl.room_code.set(None);
    ctrl.is_host.set(false);
    ctrl.seats.set(Vec::new());
    ctrl.notice.set(notice);
    ctrl.screen.set(Screen::Home);
}

fn apply_match_action(ctrl: Controller, m: &mut MatchState, action: &Action) {
    match *action {
        Action::Click { x, y, button } => {
            m.handle_click(x, y, button);
            ctrl.hud.set(m.hud());
        }
        Action::Hover { x, y } => m.handle_hover(x, y),
        Action::BoxPreview(rect) => m.select_rect = Some(rect),
        Action::BoxSelect(rect) => {
            m.handle_box_select(rect);
            ctrl.hud.set(m.hud());
        }
        Action::QuickSelect(target) => {
            m.quick_select(target);
            ctrl.hud.set(m.hud());
        }
        Action::Tactical(action) => {
            apply_tactical_action(m, action);
            ctrl.hud.set(m.hud());
        }
        Action::Pan { dx, dy } => m.camera.pan_screen(dx, dy),
        Action::Zoom { delta } => {
            let factor = if delta < 0.0 { 1.1 } else { 0.9 };
            m.camera.zoom_by(factor);
        }
        Action::QueueTrain(kind) => m.queue_train(kind),
        Action::StartBuild(choice) => {
            m.start_build(choice);
            ctrl.hud.set(m.hud());
        }
        Action::Research(order) => m.pending_commands.push(Command::Research(order)),
        Action::AdvanceAge => m.pending_commands.push(Command::AdvanceAge),
        Action::StartSolo { .. }
        | Action::HostOnline { .. }
        | Action::JoinOnline { .. }
        | Action::AddAi
        | Action::StartLobbyMatch
        | Action::Leave => {}
    }
}

fn apply_tactical_action(m: &mut MatchState, action: TacticalAction) {
    match action {
        TacticalAction::AssignGroup(slot) => m.assign_group(slot),
        TacticalAction::RecallGroup(slot) => m.recall_group(slot),
        TacticalAction::StartAttack => m.start_attack_targeting(),
        TacticalAction::StartGarrison => m.start_garrison_targeting(),
        TacticalAction::Ungarrison => m.ungarrison(),
        TacticalAction::Cancel => m.cancel_mode(),
    }
}

#[cfg(target_arch = "wasm32")]
fn render_web(state: &mut MatchState, renderer: &mut Option<Canvas2dRenderer>) {
    if renderer.is_none() {
        *renderer = Canvas2dRenderer::attach("rise-viewport");
    }
    if let Some(renderer) = renderer {
        renderer.sync_size(&mut state.camera);
        let overlay = state.overlay();
        renderer.render(&state.world, &state.camera, &state.selected, overlay);
    }
}
