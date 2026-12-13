use std::{cell::RefCell, rc::Rc};

use super::{Controller, Runtime, SessionMode, Speed, enter_solo, reset_to_home};
use crate::match_state::SaveSlot;
use rise_core::{
    Command, FactionId, ManagementOrder, ResourceKind,
    sim::{AID_SIZE, CouncilOrder, Seat},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Panel {
    Battlefield,
    Menu,
    Display,
    Saves,
    Guide,
    Standings,
    Diplomacy,
    Research,
    Wonders,
    Economy(ResourceKind),
    Cities(rise_core::EntityId),
    Production,
    Council(Seat),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Control {
    Panel(Panel),
    Pause,
    Speed,
    Save(SaveSlot),
    SaveAndQuit,
    Resume(SaveSlot),
    Rematch,
    Aid(FactionId, ResourceKind),
    Economy(crate::match_state::ledger::Directive),
    Council(CouncilOrder),
    Envoy(rise_core::sim::EnvoyOrder),
}

impl Panel {
    pub(crate) fn running(self, session: &SessionMode, speed: Option<Speed>) -> Option<Speed> {
        match session {
            SessionMode::Guest { .. } | SessionMode::Host { .. } => Some(Speed::Normal),
            SessionMode::Solo if self == Self::Battlefield => speed,
            SessionMode::Solo => None,
        }
    }
}

impl Controller {
    pub(super) fn reset_controls(self) {
        self.panel.set(Panel::Battlefield);
        self.paused.set(false);
        self.hint.set(None);
        self.speed.set(Speed::Normal);
        self.objective.set(None);
    }

    pub(super) fn running(self, session: &SessionMode) -> Option<Speed> {
        self.panel
            .get()
            .running(session, (!self.paused.get()).then(|| self.speed.get()))
    }
}

pub(super) fn handle(ctrl: Controller, rt: &Rc<RefCell<Runtime>>, control: Control) {
    if !matches!(
        control,
        Control::Panel(_)
            | Control::Aid(..)
            | Control::Economy(_)
            | Control::Council(_)
            | Control::Envoy(_)
    ) && !matches!(rt.borrow().session, SessionMode::Solo)
    {
        return;
    }
    match control {
        Control::Council(order) => legislate(ctrl, &mut rt.borrow_mut(), order),
        Control::Envoy(order) => negotiate(ctrl, &mut rt.borrow_mut(), order),
        Control::Aid(id, resource) => send_aid(ctrl, &mut rt.borrow_mut(), id, resource),
        Control::Economy(directive) => super::ledger::direct(ctrl, &mut rt.borrow_mut(), directive),
        Control::Panel(panel) => choose_panel(ctrl, &mut rt.borrow_mut(), panel),
        Control::Pause => toggle_pause(ctrl, &mut rt.borrow_mut()),
        Control::Speed => ctrl.speed.update(|s| *s = s.next()),
        Control::Rematch => {
            let restart = rt
                .borrow()
                .match_state
                .as_ref()
                .filter(|state| state.expedition.is_none())
                .map(|state| state.rematch());
            if let Some(state) = restart {
                enter_solo(ctrl, rt, state);
            }
        }
        Control::Resume(slot) => resume(ctrl, rt, slot),
        Control::Save(slot) => save(ctrl, rt, slot, AfterSave::Menu),
        Control::SaveAndQuit => save(ctrl, rt, SaveSlot::Automatic, AfterSave::Exit),
    }
}

fn resume(ctrl: Controller, rt: &Rc<RefCell<Runtime>>, slot: SaveSlot) {
    match slot.read() {
        Ok(state) => {
            enter_solo(ctrl, rt, state);
            ctrl.paused.set(true);
        }
        Err(error) => ctrl.notice.set(Some(error.into())),
    }
}

fn legislate(ctrl: Controller, runtime: &mut Runtime, order: CouncilOrder) {
    let Panel::Council(seat) = ctrl.panel.get() else {
        return;
    };
    let Some(state) = runtime.match_state.as_mut() else {
        return;
    };
    let owner = state.local_faction;
    let world = &state.world;
    if world.winner.is_some() {
        return;
    }
    let faction = &world.factions[&owner];
    let error = match order {
        CouncilOrder::Propose(law) => match world.council_offer(owner, law) {
            Ok(offer) if seat == law.seat() => {
                crate::match_state::shortfall(faction.resources, offer.cost)
            }
            Ok(_) | Err(_) => Some("The council cannot consider this proposal now.".into()),
        },
        CouncilOrder::Withdraw => faction
            .council
            .pending()
            .is_none()
            .then(|| "The vote has already ended.".into()),
    };
    if let Some(message) = error {
        ctrl.notice.set(Some(message));
        ctrl.play(super::Cue::Denied);
        return;
    }
    state
        .pending_commands
        .push(Command::Manage(ManagementOrder::Council(order)));
    if matches!(runtime.session, SessionMode::Solo) {
        state.plan_solo();
        ctrl.report(state);
        ctrl.notice.set(None);
    } else {
        ctrl.notice.set(Some("Request sent to the council.".into()));
    }
    ctrl.play(super::Cue::Order);
}

fn toggle_pause(ctrl: Controller, runtime: &mut Runtime) {
    ctrl.paused.update(|p| *p = !*p);
    if ctrl.paused.get()
        && let Some(state) = runtime.match_state.as_mut()
    {
        state.plan_solo();
        ctrl.report(state);
    }
}

fn choose_panel(ctrl: Controller, runtime: &mut Runtime, panel: Panel) {
    ctrl.panel.set(panel);
    ctrl.hint.set(None);
    ctrl.notice.set(None);
    if !matches!(
        panel,
        Panel::Economy(_)
            | Panel::Cities(_)
            | Panel::Production
            | Panel::Council(_)
            | Panel::Diplomacy
            | Panel::Wonders
            | Panel::Research
    ) {
        return;
    }
    let Some(state) = runtime.match_state.as_mut() else {
        return;
    };
    if matches!(runtime.session, SessionMode::Solo) {
        state.plan_solo();
    }
    state.clear_hover();
    ctrl.report(state);
    ctrl.refresh_ledger(state);
}

fn negotiate(ctrl: Controller, runtime: &mut Runtime, order: rise_core::sim::EnvoyOrder) {
    if ctrl.panel.get() != Panel::Diplomacy {
        return;
    }
    let Some(state) = runtime.match_state.as_mut() else {
        return;
    };
    if let Err(reason) = state.world.envoy_cost(state.local_faction, order) {
        ctrl.notice
            .set(Some(crate::match_state::diplomacy::problem(reason)));
        ctrl.play(super::Cue::Denied);
        return;
    }
    state
        .pending_commands
        .push(Command::Manage(ManagementOrder::Envoy(order)));
    if matches!(runtime.session, SessionMode::Solo) {
        state.plan_solo();
        ctrl.report(state);
        ctrl.notice.set(None);
    } else {
        ctrl.notice
            .set(Some("Sent to the host. Waiting for the next turn.".into()));
    }
    ctrl.play(super::Cue::Order);
}

fn send_aid(ctrl: Controller, runtime: &mut Runtime, id: FactionId, resource: ResourceKind) {
    let Some(state) = runtime.match_state.as_mut() else {
        return;
    };
    if !state.world.can_send_aid(state.local_faction, id, resource) {
        ctrl.notice
            .set(Some("These supplies are no longer available.".into()));
        ctrl.play(super::Cue::Denied);
        return;
    }
    let name = state.world.factions[&id].name.clone();
    let order = Command::Manage(ManagementOrder::Aid {
        recipient: id,
        resource,
    });
    state.pending_commands.push(order);
    let status = if matches!(runtime.session, SessionMode::Solo) {
        state.plan_solo();
        ctrl.report(state);
        "Sent"
    } else {
        "Offered"
    };
    ctrl.notice.set(Some(format!(
        "{status} {AID_SIZE} {} to {name}.",
        resource.label()
    )));
    ctrl.play(super::Cue::Order);
}

#[derive(Clone, Copy)]
enum AfterSave {
    Menu,
    Exit,
}

fn save(ctrl: Controller, rt: &Rc<RefCell<Runtime>>, slot: SaveSlot, next: AfterSave) {
    let result = rt.borrow().match_state.as_ref().map(|state| {
        slot.write(state)
            .map(|()| state.expedition.as_ref().map(|e| e.battle().target))
    });
    match result {
        Some(Ok(Some(target))) if matches!(next, AfterSave::Exit) => reset_to_home(
            ctrl,
            rt,
            Some(format!(
                "{} saved. Open Crown of Tides to resume.",
                target.spec().name
            )),
        ),
        Some(Ok(None)) if matches!(next, AfterSave::Exit) => reset_to_home(
            ctrl,
            rt,
            Some("Match saved. Choose Continue to return.".into()),
        ),
        Some(Ok(_)) => {
            ctrl.panel.set(Panel::Menu);
            let label = if slot == SaveSlot::Automatic {
                "Campaign"
            } else {
                slot.label()
            };
            ctrl.notice
                .set(Some(format!("{label} saved on this device.")));
        }
        Some(Err(error)) => ctrl.notice.set(Some(error.into())),
        None => ctrl.notice.set(Some("Start a match to save it.".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_player_panels_suspend_play_independently_of_the_pause_button() {
        for speed in [None, Some(Speed::Normal), Some(Speed::Rapid)] {
            assert_eq!(Panel::Battlefield.running(&SessionMode::Solo, speed), speed);
            for panel in [
                Panel::Guide,
                Panel::Menu,
                Panel::Display,
                Panel::Saves,
                Panel::Standings,
                Panel::Diplomacy,
                Panel::Wonders,
                Panel::Research,
                Panel::Production,
                Panel::Economy(ResourceKind::Wealth),
                Panel::Council(Seat::Charter),
            ] {
                assert_eq!(panel.running(&SessionMode::Solo, speed), None);
            }
        }
    }
}
