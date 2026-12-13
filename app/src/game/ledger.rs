use super::{Controller, Cue, MatchState, Panel, Runtime, SessionMode, feedback};
use crate::match_state::ledger::{Directive, Ledger, QueueEdit};
use rise_core::{
    Command, ManagementOrder, ProductionOrder, ResearchOrder, ResearchProject, TechTrack,
};

impl Controller {
    pub(super) fn refresh_ledger(self, state: &MatchState) {
        let ledger = match self.panel.get() {
            Panel::Economy(kind) => state.ledger(kind),
            Panel::Cities(_) => state.ledger(rise_core::ResourceKind::Food),
            Panel::Production => Ledger {
                producers: state.training_sites(),
                ..Ledger::default()
            },
            Panel::Battlefield
            | Panel::Menu
            | Panel::Display
            | Panel::Saves
            | Panel::Wonders
            | Panel::Research
            | Panel::Diplomacy
            | Panel::Standings
            | Panel::Guide
            | Panel::Council(_) => return,
        };
        if self.ledger.with(|current| *current != ledger) {
            self.ledger.set(ledger);
        }
    }
}

pub(super) fn direct(ctrl: Controller, rt: &mut Runtime, directive: Directive) {
    let panel = ctrl.panel.get();
    let opening = panel == Panel::Battlefield
        && ctrl.hud.with(|h| {
            h.catalog
                .opening_city
                .is_some_and(|(city, _)| directive == Directive::citizen(city))
        });
    if !opening
        && !matches!(
            panel,
            Panel::Economy(_) | Panel::Cities(_) | Panel::Production
        )
    {
        return;
    };
    let Some(state) = rt.match_state.as_mut() else {
        return;
    };
    ctrl.notice.set(None);
    match plan(ctrl, state, directive) {
        Ok(Some((command, message))) => {
            ctrl.play(Cue::feedback(Some(&command)));
            state.pending_commands.push(command);
            if matches!(rt.session, SessionMode::Solo) {
                state.plan_solo();
                ctrl.notice.set(Some(message.into()));
            } else {
                ctrl.notice
                    .set(Some("Order sent. Waiting for the next turn.".into()));
            }
        }
        Ok(None) => {
            ctrl.panel.set(Panel::Battlefield);
            ctrl.play(Cue::Order);
        }
        Err(message) => {
            ctrl.notice.set(Some(message));
            ctrl.play(Cue::Denied);
        }
    }
    ctrl.report(state);
    ctrl.refresh_ledger(state);
}

fn plan(
    ctrl: Controller,
    state: &mut MatchState,
    directive: Directive,
) -> Result<Option<(Command, &'static str)>, String> {
    if ctrl
        .hud
        .with(|h| h.winner.is_some() || h.standings.defeated)
        && !matches!(directive, Directive::Locate(_))
    {
        return Err("Your match is complete.".into());
    }
    let planned = match directive {
        Directive::Locate(id) => {
            state
                .known_position(id)
                .ok_or("This site is no longer yours.")?;
            state.visit_arrival(id);
            state.clear_hover();
            return Ok(None);
        }
        Directive::Build { city, kind } => {
            state.plan_building(city, kind)?;
            return Ok(None);
        }
        Directive::Training(id, edit) => edit_queue(state, id, edit)?,
        Directive::Assign(id) => assign(state, id)?,
        Directive::Release(id) => {
            if slots(state, id)?.assigned == 0 {
                return Err("No citizens assigned.".into());
            }
            (
                Command::Manage(ManagementOrder::Staff(rise_core::Staffing::Release(id))),
                "Citizen available for a new job.",
            )
        }
        Directive::Commerce => {
            let track = TechTrack::Commerce;
            if let Some(error) = ctrl
                .hud
                .with(|h| feedback::research(h, ResearchProject::Technology(track)))
            {
                return Err(error);
            }
            (
                Command::Research(ResearchOrder::Library(track)),
                "Commerce research queued.",
            )
        }
    };
    Ok(Some(planned))
}

fn slots(
    state: &MatchState,
    id: rise_core::EntityId,
) -> Result<rise_core::sim::WorkerSlots, &'static str> {
    state
        .own_position(id)
        .and_then(|_| state.world.worker_slots(id))
        .ok_or("This job is no longer available.")
}

fn assign(
    state: &MatchState,
    id: rise_core::EntityId,
) -> Result<(Command, &'static str), &'static str> {
    if slots(state, id)?.available() == 0 {
        return Err("This workplace is fully staffed.");
    }
    if state.idle_citizen_count() == 0 {
        return Err("Recruit a citizen or release one from a job first.");
    }
    Ok((
        Command::Manage(ManagementOrder::Staff(rise_core::Staffing::Fill(id))),
        "Citizen assigned.",
    ))
}

fn edit_queue(
    state: &MatchState,
    building: rise_core::EntityId,
    edit: QueueEdit,
) -> Result<(Command, &'static str), String> {
    let owner = state.local_faction;
    let world = &state.world;
    let site = world
        .producer(owner, building)
        .ok_or("This training site is unavailable.")?;
    let configure = |order| Command::Manage(ManagementOrder::Production { building, order });
    Ok(match edit {
        QueueEdit::Recruit(kind) => {
            let offer = world
                .training_offer(owner, building, kind)
                .map_err(|block| feedback::training_block(kind, block))?;
            if let Some(error) =
                crate::match_state::shortfall(world.factions[&owner].resources, offer.cost)
            {
                return Err(error);
            }
            (
                Command::Train { building, kind },
                "Added to the training queue.",
            )
        }
        QueueEdit::Repeat(kind) => {
            if !site.queue.iter().any(|unit| unit.kind == kind) {
                return Err("Queue this unit first.".into());
            }
            (
                configure(ProductionOrder::Repeat(kind)),
                "Training will repeat when the queue is empty.",
            )
        }
        QueueEdit::Finish => {
            if site.repeating().is_none() {
                return Err("Training is no longer repeating.".into());
            }
            (
                configure(ProductionOrder::FinishQueue),
                "Training will stop after the current queue.",
            )
        }
        QueueEdit::CancelLast => {
            if site.queue.is_empty() {
                return Err("There are no recruits in this queue.".into());
            }
            (
                Command::Manage(ManagementOrder::CancelTraining(building)),
                "Last training order canceled and refunded.",
            )
        }
    })
}
