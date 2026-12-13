use crate::{
    Age, BuildingKind, Command, Faction, FactionId, ManagementOrder, TICKS_PER_SECOND, World,
    sim::{ANSWER_SECONDS, Accord, EnvoyOrder, PactPhase, Response},
};
use std::cmp::Reverse;

const CONSIDERATION_SECONDS: u32 = 4;
const CONGRESS_SECONDS: u64 = 360;

pub(super) fn answer(world: &World, state: &Faction) -> Option<Command> {
    let meeting = world.envoy(state.id)?;
    let proposal = meeting.proposal;
    if meeting.phase != PactPhase::Proposed
        || proposal.recipient != state.id
        || meeting.seconds() > ANSWER_SECONDS - CONSIDERATION_SECONDS
    {
        return None;
    }
    let reply = |response| EnvoyOrder::Reply { proposal, response };
    let accept = reply(Response::Accept);
    let willing = world.envoy_cost(state.id, accept).is_ok()
        && interested(world, state, proposal.sender, proposal.terms);
    Some(Command::Manage(ManagementOrder::Envoy(if willing {
        accept
    } else {
        reply(Response::Decline)
    })))
}

fn interested(world: &World, state: &Faction, other: FactionId, terms: Accord) -> bool {
    let ours = world.territory_percent(state.id);
    let theirs = world.territory_percent(other);
    if world
        .victory_bids()
        .any(|(id, _)| id != other && id != state.id)
    {
        return true;
    }
    if ours > theirs + 12 && world.settings().victory != crate::sim::VictoryRule::Prestige {
        return false;
    }
    match terms {
        Accord::Truce => ours <= theirs + 2 || world.intruders(state.id).any(|u| u.owner == other),
        Accord::Trade => state.resources.food >= terms.deposit().food + 40,
        Accord::Scholars => state.age <= world.factions[&other].age || ours <= theirs,
    }
}

pub(super) fn approach(world: &World, state: &Faction) -> Option<Command> {
    if !world.diplomacy_enabled() || state.age < Age::Classical || world.envoy(state.id).is_some() {
        return None;
    }
    let seconds = world.tick.0 / u64::from(TICKS_PER_SECOND);
    let seat = u64::from(state.id.0);
    if seconds % CONGRESS_SECONDS != 150 + seat * 22 {
        return None;
    }
    let abroad = world
        .factions
        .values()
        .filter(|f| !f.defeated && f.id != state.id)
        .count();
    if abroad < 2 {
        return None;
    }
    let terms = if world.victory_bids().next().is_some() {
        Accord::Truce
    } else if state.resources.food > 220 {
        Accord::Trade
    } else {
        Accord::Scholars
    };
    let offer = |recipient| EnvoyOrder::Offer { recipient, terms };
    let partner = world
        .known_buildings(state.id)
        .filter(|b| b.kind == BuildingKind::City && b.owner != state.id)
        .map(|b| b.owner)
        .filter(|&id| world.envoy_cost(state.id, offer(id)).is_ok())
        .min_by_key(|&id| {
            let occupied = world.capital_sieges().any(|s| s.occupier == id);
            (
                occupied,
                world.territory_percent(id),
                Reverse(world.city_count(id)),
                id,
            )
        })?;
    Some(Command::Manage(ManagementOrder::Envoy(offer(partner))))
}
