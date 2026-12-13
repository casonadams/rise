use super::{Action, Controller, TacticalAction};
use crate::match_state::{HudState, shortfall};
use rise_core::sim::TrainingBlock;
use rise_core::{Age, ResearchOrder, ResearchProject};

pub(super) fn allow(ctrl: Controller, action: &Action) -> bool {
    if matches!(action, Action::Hover { .. } | Action::Camera(_)) {
        return true;
    }
    let error = ctrl.hud.with(|h| problem(h, action));
    let ok = error.is_none();
    ctrl.notice.set(error);
    ctrl.hint.set(None);
    ok
}

pub(crate) fn problem(h: &HudState, action: &Action) -> Option<String> {
    match action {
        Action::QueueTrain(kind) => training(h, *kind),
        Action::Research(ResearchOrder::Library(track)) => {
            research(h, ResearchProject::Technology(*track))
        }
        Action::Research(ResearchOrder::Allegiance { .. }) => {
            shortfall(h.resources, h.tower_research?.cost)
        }
        Action::AdvanceAge => research(h, ResearchProject::AdvanceTo(h.age.next()?)),
        Action::Tactical(TacticalAction::Dispatch(service)) => {
            let board = h.selection.flights.as_ref()?;
            match board.offer(*service) {
                Ok(q) => shortfall(h.resources, q.price),
                Err(reason) => Some(crate::match_state::aviation::problem(reason).into()),
            }
        }
        Action::Tactical(TacticalAction::Trade(super::TradeAction::Exchange(order))) => {
            let (_, deal) = h
                .catalog
                .trades
                .iter()
                .find(|(action, _)| action == order)?;
            shortfall(h.resources, deal.price)
        }
        Action::Tactical(_)
        | Action::QuickSelect(_)
        | Action::StartBuild(_)
        | Action::Click { .. }
        | Action::BoxSelect(_)
        | Action::Camera(_)
        | Action::Hover { .. }
        | Action::Session(_)
        | Action::Crown(_)
        | Action::Replay(_)
        | Action::StartSolo { .. }
        | Action::HostOnline { .. }
        | Action::JoinOnline { .. }
        | Action::Configure(_)
        | Action::AddAi
        | Action::StartLobbyMatch
        | Action::Leave => None,
    }
}

pub(super) fn research(h: &HudState, project: ResearchProject) -> Option<String> {
    if !h.catalog.has(rise_core::BuildingKind::Library) {
        return Some("Build a Library before starting research.".into());
    }
    if h.research.iter().any(|(job, _)| *job == project) {
        return Some("Research already in the queue.".into());
    }
    if project == ResearchProject::AdvanceTo(Age::Classical) && h.tech.classical_techs_missing() > 0
    {
        return Some("Complete two technologies before advancing to the Classical Age.".into());
    }
    match h.catalog.project(project) {
        Some(offer) => shortfall(h.resources, offer.cost),
        None => Some("Maximum level reached.".into()),
    }
}

fn training(h: &HudState, kind: rise_core::UnitKind) -> Option<String> {
    match h.catalog.unit(kind) {
        Ok(offer) => shortfall(h.resources, offer.cost),
        Err(block) => Some(training_block(kind, block).into()),
    }
}

pub(super) fn training_block(kind: rise_core::UnitKind, block: TrainingBlock) -> &'static str {
    match block {
        TrainingBlock::Producer => "Select a working building to train this unit.",
        TrainingBlock::Population => "Population limit reached. Research Military or build a city.",
        TrainingBlock::FishingGround => {
            "Explore for another shoal before training more fishing boats."
        }
        TrainingBlock::TradeRoute if kind == rise_core::UnitKind::TradeShip => {
            "A trade ship needs two harbors and an unused sea route."
        }
        TrainingBlock::TradeRoute => "A caravan needs two secure cities and an unused route.",
        TrainingBlock::QueueFull => {
            "Training queue full. Cancel the last order or wait for a unit."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_state::MatchState;
    use crate::skirmish::SoloSetup;
    use rise_core::{Nation, TechTrack};

    #[test]
    fn feedback_uses_discounted_costs_and_checks_age_gates_first() {
        let game = MatchState::skirmish(0, "Ada", SoloSetup::new(Nation::Greece));
        let mut hud = game.hud();
        hud.resources = rise_core::Resources::default();
        let missing = problem(
            &hud,
            &Action::Research(ResearchOrder::Library(TechTrack::Civic)),
        )
        .unwrap();
        assert!(missing.contains("102 Food"));
        assert!(
            problem(&hud, &Action::AdvanceAge)
                .unwrap()
                .contains("two technologies")
        );
    }
}
