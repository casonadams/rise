use super::{Controller, Cue, Runtime, Screen, enter_solo, reset_to_home};
use crate::match_state::{MatchState, SaveSlot, Voyage};
use rise_core::{
    Nation,
    ai::Difficulty,
    crown::{Block, Decree, Dispatch, Funding, Province, Reign},
};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Copy, Debug)]
pub(crate) enum CrownAction {
    Open,
    Begin(Nation, Difficulty),
    Decree(Decree),
    Order(Dispatch),
    Sail(Province, Funding),
    Return,
    Withdraw,
}

pub(super) fn handle(ctrl: Controller, rt: &Rc<RefCell<Runtime>>, action: CrownAction) {
    ctrl.notice.set(None);
    if let Err(e) = perform(ctrl, rt, action) {
        ctrl.notice.set(Some(e.into()));
        ctrl.play(Cue::Denied);
    }
}

fn perform(
    ctrl: Controller,
    rt: &Rc<RefCell<Runtime>>,
    action: CrownAction,
) -> Result<(), &'static str> {
    match action {
        CrownAction::Open => open(ctrl, rt),
        CrownAction::Begin(nation, difficulty) => {
            let seed =
                crate::identity::random_u64().map_err(|_| "Could not generate a campaign seed.")?;
            record(ctrl, Reign::new(seed, nation, difficulty))
        }
        CrownAction::Decree(d) => manage(ctrl, |s| s.decree(d)),
        CrownAction::Order(d) => manage(ctrl, |s| s.dispatch(d)),
        CrownAction::Sail(p, funding) => sail(ctrl, rt, p, funding),
        CrownAction::Return | CrownAction::Withdraw => return_to_chart(ctrl, rt, action),
    }
}

fn open(ctrl: Controller, rt: &Rc<RefCell<Runtime>>) -> Result<(), &'static str> {
    if ctrl.screen.get() != Screen::Home {
        return Ok(());
    }
    match Voyage::read() {
        Ok(Some(Voyage::Field(game))) => {
            enter_solo(ctrl, rt, *game);
            ctrl.paused.set(true);
        }
        Ok(Some(Voyage::Chart(reign))) => show(ctrl, Some(reign)),
        Ok(None) => show(ctrl, None),
        Err(error) => {
            show(ctrl, None);
            return Err(error);
        }
    }
    Ok(())
}

fn show(ctrl: Controller, reign: Option<Reign>) {
    ctrl.reign.set(reign.map(Rc::new));
    ctrl.screen.set(Screen::Crown);
}

fn record(ctrl: Controller, reign: Reign) -> Result<(), &'static str> {
    if ctrl.screen.get() != Screen::Crown {
        return Err("Return to the campaign map first.");
    }
    Voyage::write_chart(&reign)?;
    ctrl.reign.set(Some(Rc::new(reign)));
    ctrl.play(Cue::Order);
    Ok(())
}

fn manage(
    ctrl: Controller,
    action: impl FnOnce(&mut Reign) -> Result<(), Block>,
) -> Result<(), &'static str> {
    let mut s = ctrl.reign.get().ok_or("Begin a campaign first.")?;
    action(Rc::make_mut(&mut s)).map_err(reason)?;
    record(ctrl, Rc::unwrap_or_clone(s))
}

fn sail(
    ctrl: Controller,
    rt: &Rc<RefCell<Runtime>>,
    p: Province,
    funding: Funding,
) -> Result<(), &'static str> {
    if ctrl.screen.get() != Screen::Crown {
        return Ok(());
    }
    let s = ctrl.reign.get().ok_or("Begin a campaign first.")?;
    let launch = s.launch(p, funding).map_err(reason)?;
    let name = crate::identity::saved_name();
    let player = if name.trim().is_empty() {
        "Commander"
    } else {
        name.trim()
    };
    let game = MatchState::crossing(launch, player);
    SaveSlot::Automatic.write(&game)?;
    enter_solo(ctrl, rt, game);
    Ok(())
}

pub(super) fn save_outcome(game: &MatchState) -> Result<(), &'static str> {
    if let Some(e) = &game.expedition {
        let next = e.finish(&game.world).map_err(reason)?;
        Voyage::write_chart(&next)?;
    }
    Ok(())
}

fn return_to_chart(
    ctrl: Controller,
    rt: &Rc<RefCell<Runtime>>,
    action: CrownAction,
) -> Result<(), &'static str> {
    let next = {
        let guard = rt.borrow();
        let game = guard
            .match_state
            .as_ref()
            .ok_or("This battle has already ended.")?;
        let voyage = game
            .expedition
            .as_ref()
            .ok_or("This is not a Crown of Tides battle.")?;
        if matches!(action, CrownAction::Withdraw) && game.world.winner.is_none() {
            voyage.withdraw()
        } else {
            voyage.finish(&game.world).map_err(reason)?
        }
    };
    Voyage::write_chart(&next)?;
    reset_to_home(ctrl, rt, None);
    show(ctrl, Some(next));
    Ok(())
}

pub(crate) fn reason(block: Block) -> &'static str {
    match block {
        Block::GameOver => "The campaign is complete.",
        Block::HomePort => "Home ports are permanent.",
        Block::OutOfReach => "Claim an adjacent province first.",
        Block::NotHeld => "Claim this province before fortifying it.",
        Block::AlreadyFortified => "A garrison is already here.",
        Block::NotIndependent => "Only independent provinces can sign a charter.",
        Block::Truce => "A truce is in force.",
        Block::RequiresBattle => "You must win Meridian in battle.",
        Block::Unthreatened => "This province is safe for the season.",
        Block::NotEnoughCoins(_) => "You need more coins. Trade for a season or take a port.",
        Block::InProgress => "Finish the battle or withdraw to return to the campaign.",
        Block::WrongBattle => "This result belongs to a different expedition.",
    }
}
