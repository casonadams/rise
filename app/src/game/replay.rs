use super::{Action, Controller, Panel, Runtime, Screen, Speed, apply_camera};
use crate::match_state::recording::{Moment, Playback, Replay};
use crate::match_state::{ClickKind, MatchState};
use n0_future::time::Instant;
use rise_core::{FactionId, TICKS_PER_SECOND, Tick};
use std::{rc::Rc, time::Duration};

#[derive(Clone, Copy, Debug)]
pub(crate) enum ReplayAction {
    Open,
    OpenAt(Tick),
    Close,
    Toggle,
    Speed,
    Jump(Tick),
    Watch(FactionId),
    Highlight(Moment),
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Progress {
    pub(crate) start: Tick,
    pub(crate) end: Tick,
    pub(crate) position: Tick,
    pub(crate) seeking: Option<Tick>,
    pub(crate) viewer: FactionId,
    pub(crate) moments: Rc<[Moment]>,
    pub(crate) seats: Rc<[Perspective]>,
    pub(crate) fault: Option<&'static str>,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Perspective {
    pub(crate) id: FactionId,
    pub(crate) nation: rise_core::Nation,
    pub(crate) player: String,
}

pub(super) struct ReplaySession {
    seats: Rc<[Perspective]>,
    playback: Playback,
    seeking: Option<Tick>,
    fault: Option<&'static str>,
}

impl ReplaySession {
    fn update(&self, ctrl: Controller) {
        ctrl.progress.set(Some(Progress {
            start: self.playback.start(),
            end: self.playback.end(),
            position: self.playback.position(),
            seeking: self.seeking,
            viewer: self.playback.game.local_faction,
            moments: self.playback.moments.clone(),
            seats: self.seats.clone(),
            fault: self.fault,
        }));
        ctrl.hud.set(self.playback.game.hud());
    }

    fn jump(&mut self, target: Tick) {
        if self.fault.is_some() {
            return;
        }
        let target = target.clamp(self.playback.start(), self.playback.end());
        if let Err(problem) = self.playback.seek_from_nearest(target) {
            self.fault = Some(problem);
            self.seeking = None;
            return;
        }
        self.seeking = (target != self.playback.position()).then_some(target);
    }

    fn advance(&mut self, steps: u32) -> Result<(), &'static str> {
        if self.fault.is_some() {
            return Ok(());
        }
        if let Some(target) = self.seeking {
            let frame = Instant::now();
            while self.playback.position() < target {
                self.playback.advance()?;
                if frame.elapsed() >= Duration::from_millis(7) {
                    return Ok(());
                }
            }
            self.seeking = None;
        } else {
            for _ in 0..steps {
                self.playback.advance()?;
            }
        }
        Ok(())
    }
}

fn open(ctrl: Controller, runtime: &mut Runtime, at: Option<Tick>) -> Result<(), &'static str> {
    let replay = match ctrl.screen.get() {
        Screen::Playing => runtime
            .match_state
            .as_ref()
            .and_then(MatchState::replay)
            .ok_or("A replay will be available once the match ends.")?,
        Screen::Home => Replay::read()?,
        Screen::Lobby | Screen::Crown | Screen::Replay => return Ok(()),
    };
    let playback = replay.open()?;
    let seats = playback
        .game
        .world
        .factions
        .iter()
        .map(|(&id, f)| Perspective {
            id,
            nation: f.nation,
            player: f.name.clone(),
        })
        .collect();
    let mut session = ReplaySession {
        seats,
        playback,
        seeking: None,
        fault: None,
    };
    ctrl.reset_controls();
    ctrl.notice.set(None);
    if let Some(tick) = at {
        session.jump(tick);
        ctrl.paused.set(true);
    }
    session.update(ctrl);
    runtime.replay = Some(session);
    #[cfg(target_arch = "wasm32")]
    {
        runtime.renderer = None;
    }
    ctrl.screen.set(Screen::Replay);
    Ok(())
}

fn close(ctrl: Controller, runtime: &mut Runtime) {
    runtime.replay = None;
    ctrl.progress.set(None);
    ctrl.reset_controls();
    ctrl.notice.set(None);
    #[cfg(target_arch = "wasm32")]
    {
        runtime.renderer = None;
    }
    if let Some(game) = &runtime.match_state {
        ctrl.hud.set(game.hud());
        ctrl.panel.set(Panel::Standings);
        ctrl.screen.set(Screen::Playing);
    } else {
        ctrl.screen.set(Screen::Home);
    }
}

pub(super) fn handle(ctrl: Controller, runtime: &mut Runtime, action: ReplayAction) {
    let Some(session) = runtime.replay.as_mut() else {
        let at = match action {
            ReplayAction::Open => None,
            ReplayAction::OpenAt(tick) => Some(tick),
            ReplayAction::Close
            | ReplayAction::Toggle
            | ReplayAction::Speed
            | ReplayAction::Jump(_)
            | ReplayAction::Watch(_)
            | ReplayAction::Highlight(_) => return,
        };
        if let Err(error) = open(ctrl, runtime, at) {
            ctrl.notice.set(Some(error.into()));
        }
        return;
    };
    match action {
        ReplayAction::Open | ReplayAction::OpenAt(_) => return,
        ReplayAction::Close => return close(ctrl, runtime),
        ReplayAction::Toggle if session.playback.position() == session.playback.end() => {
            session.jump(session.playback.start());
            ctrl.paused.set(false);
        }
        ReplayAction::Toggle => ctrl.paused.update(|v| *v = !*v),
        ReplayAction::Speed => ctrl.speed.update(|s| *s = s.next()),
        ReplayAction::Jump(tick) => session.jump(tick),
        ReplayAction::Watch(id) => session.playback.watch(id),
        ReplayAction::Highlight(moment) => {
            session.jump(Tick(
                moment
                    .tick
                    .0
                    .saturating_sub(u64::from(3 * TICKS_PER_SECOND)),
            ));
            session.playback.watch(moment.owner);
            let game = &mut session.playback.game;
            game.show_map(rise_render::MapMode::Inset);
            game.camera.focus_world(moment.place);
            ctrl.paused.set(false);
        }
    }
    session.update(ctrl);
}

pub(super) fn inspect(ctrl: Controller, runtime: &mut Runtime, action: &Action) {
    let Some(session) = &mut runtime.replay else {
        return;
    };
    let game = &mut session.playback.game;
    match *action {
        Action::Replay(a) => return handle(ctrl, runtime, a),
        Action::Camera(camera) => apply_camera(game, camera),
        Action::Hover { x, y } => game.handle_hover(x, y),
        Action::Click { x, y, .. } => game.handle_click(x, y, ClickKind::Select),
        Action::BoxSelect(rect) => game.handle_box_select(rect),
        Action::QuickSelect(target) => game.quick_select(target),
        Action::Session(_)
        | Action::Crown(_)
        | Action::StartSolo { .. }
        | Action::HostOnline { .. }
        | Action::JoinOnline { .. }
        | Action::Configure(_)
        | Action::AddAi
        | Action::StartLobbyMatch
        | Action::Leave
        | Action::Tactical(_)
        | Action::QueueTrain(_)
        | Action::StartBuild(_)
        | Action::Research(_)
        | Action::AdvanceAge => return,
    }
    if matches!(action, Action::Camera(_) | Action::Hover { .. }) {
        ctrl.hud.update(|hud| game.refresh_hover(hud));
    } else {
        ctrl.hud.set(game.hud());
    }
}

pub(super) fn speed(ctrl: Controller) -> Option<Speed> {
    let seeking = ctrl
        .progress
        .with(|p| p.as_ref().is_some_and(|p| p.seeking.is_some()));
    (seeking || !ctrl.paused.get()).then(|| ctrl.speed.get())
}

pub(super) fn advance(ctrl: Controller, runtime: &mut Runtime, steps: u32, phase: f32) {
    let Some(session) = runtime.replay.as_mut() else {
        return;
    };
    let before = session.playback.position().0;
    let seeking = session.seeking.is_some();
    if let Err(message) = session.advance(steps) {
        session.fault = Some(message);
        session.seeking = None;
    }
    let end = session.playback.position() == session.playback.end() || session.fault.is_some();
    if end {
        ctrl.paused.set(true);
    }
    if seeking
        || before / 4 != session.playback.position().0 / 4
        || (end && before != session.playback.position().0)
    {
        session.update(ctrl);
    }
    let game = &mut session.playback.game;
    game.battle.interpolate(if end { 1. } else { phase });
    #[cfg(target_arch = "wasm32")]
    super::render_web(game, &mut runtime.renderer, ctrl.options.get());
}
