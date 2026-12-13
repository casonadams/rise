mod path;
mod tracking;

pub(super) use path::Step;
pub(super) use tracking::{follow, route, tracker};

use crate::campaign::{objective_hint, objective_title};
use crate::match_state::{HudState, QuickSelect};
use rise_core::{Age, BuildingKind, UnitKind, sim::Objective};

const OPENING_ARMY: usize = 3;
const FIRST_WORKFORCE: usize = 6;

type Advice = (QuickSelect, String, &'static str);

pub(super) fn mission_advice(h: &HudState) -> Option<Advice> {
    let goal = h
        .standings
        .objectives
        .iter()
        .find(|p| !p.complete())?
        .objective;
    Some((
        mission_target(h, goal),
        objective_title(goal),
        objective_hint(goal),
    ))
}

fn development(h: &HudState) -> Advice {
    let library = QuickSelect::Building(BuildingKind::Library);
    if h.age == Age::Ancient {
        return (
            library,
            "Advance to Classical".into(),
            "Research two technologies and start the next age at the Library.",
        );
    }
    if h.tech.commerce == 0 {
        return (
            library,
            "Raise your income limit".into(),
            "Research Commerce to open trade and lift the cap on earnings.",
        );
    }
    if !h.catalog.has(BuildingKind::Market) {
        return (
            builder(h),
            "Open trade".into(),
            "Build a Market within six tiles of a city and train a Caravan.",
        );
    }
    if let Some(scout) = h.catalog.explorer {
        return (
            QuickSelect::Entity(scout),
            "Explore the frontier".into(),
            "Send your scout into the fog to find rival cities and rare resources.",
        );
    }
    (
        QuickSelect::Army,
        "Take the initiative".into(),
        "Select the army and use Shift+A to advance toward a rival city.",
    )
}

pub(super) fn builder(h: &HudState) -> QuickSelect {
    if h.idle_citizens > 0 {
        QuickSelect::IdleCitizen
    } else {
        QuickSelect::Unit(UnitKind::Citizen)
    }
}

fn defense(h: &HudState) -> Advice {
    if h.catalog.has(BuildingKind::Barracks) {
        (
            QuickSelect::Building(BuildingKind::Barracks),
            "Train infantry".into(),
            "Recruit infantry to hold cities. Add ranged units to cover their advance.",
        )
    } else {
        (
            builder(h),
            "Raise an army".into(),
            "Build a Barracks and train three infantry to protect the frontier.",
        )
    }
}

fn expedition_target(h: &HudState, goal: rise_core::sim::ExpeditionGoal) -> QuickSelect {
    use rise_core::sim::ExpeditionGoal;
    let port = QuickSelect::Building(BuildingKind::Harbor);
    match goal {
        ExpeditionGoal::Fishing(_) if h.catalog.has(BuildingKind::Harbor) => port,
        ExpeditionGoal::Shipping if h.catalog.site_count(BuildingKind::Harbor) >= 2 => port,
        ExpeditionGoal::Settlement
            if !h.standings.zone_scouted && h.catalog.has_unit(UnitKind::Scout) =>
        {
            QuickSelect::Unit(UnitKind::Scout)
        }
        ExpeditionGoal::Hold(_) if h.selection.army >= rise_core::sim::BRIDGE_GUARDS => {
            QuickSelect::Army
        }
        ExpeditionGoal::Hold(_) => defense(h).0,
        ExpeditionGoal::Fishing(_)
        | ExpeditionGoal::Settlement
        | ExpeditionGoal::Shipping
        | ExpeditionGoal::Fort => builder(h),
    }
}

fn mission_target(h: &HudState, goal: Objective) -> QuickSelect {
    let library = QuickSelect::Building(BuildingKind::Library);
    match goal {
        Objective::Expedition(goal) => expedition_target(h, goal),
        Objective::Age(_) if h.catalog.has(BuildingKind::Library) => library,
        Objective::Cities(_) if h.cities.0 >= h.cities.1 => library,
        Objective::Rare if h.catalog.has_unit(UnitKind::Merchant) => {
            QuickSelect::Unit(UnitKind::Merchant)
        }
        Objective::Rare | Objective::Trade if h.catalog.has(BuildingKind::Market) => {
            QuickSelect::Building(BuildingKind::Market)
        }
        Objective::Allegiance if h.catalog.has(BuildingKind::Watchtower) => {
            QuickSelect::Building(BuildingKind::Watchtower)
        }
        Objective::Fort if !BuildingKind::Fort.unlocked(h.age, h.tech) => library,
        Objective::Capital | Objective::Survive(_) if h.selection.army > 0 => QuickSelect::Army,
        Objective::Survive(_) | Objective::Capital => defense(h).0,
        Objective::Harvest(_)
        | Objective::Markets(_)
        | Objective::Oil
        | Objective::Smelting(_)
        | Objective::Wonders(_)
        | Objective::Age(_)
        | Objective::Cities(_)
        | Objective::Rare
        | Objective::Trade
        | Objective::Allegiance
        | Objective::Fort => builder(h),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::match_state::MatchState;
    use rise_core::{Command, FactionId, sim::Chapter};

    #[test]
    fn an_active_scout_does_not_block_the_next_development_goal() {
        let mut state = MatchState::campaign(Chapter::Assembly, "Me");
        let home = state.local_faction;
        let market = state
            .world
            .buildings
            .values_mut()
            .find(|b| b.owner == home && b.kind == BuildingKind::Woodcutter)
            .unwrap();
        market.kind = BuildingKind::Market;
        let mut h = state.hud();
        h.age = Age::Classical;
        h.tech.commerce = 1;
        h.catalog.explorer = None;
        assert!(h.catalog.has_unit(UnitKind::Scout));
        assert_eq!(development(&h).0, QuickSelect::Army);
    }

    #[test]
    fn a_fleet_alone_cannot_satisfy_a_land_objective() {
        let mut state = MatchState::campaign(Chapter::Assembly, "Me");
        for unit in state
            .world
            .units
            .values_mut()
            .filter(|u| u.owner == FactionId(0))
        {
            unit.kind = UnitKind::Warship;
        }
        assert_ne!(
            mission_target(&state.hud(), Objective::Capital),
            QuickSelect::Army
        );
    }

    #[test]
    fn settling_the_bay_switches_from_exploring_to_building_after_scouting() {
        let mut state = MatchState::campaign(Chapter::Lifeline, "Me");
        let settlement = Objective::Expedition(rise_core::sim::ExpeditionGoal::Settlement);
        let scout = state
            .world
            .units
            .values()
            .find(|u| u.kind == UnitKind::Scout && u.owner == FactionId(0))
            .unwrap()
            .id;
        assert_eq!(
            mission_target(&state.hud(), settlement),
            QuickSelect::Unit(UnitKind::Scout)
        );
        let target = state.world.mission_zone().unwrap().center;
        state.world.step(&[(
            FactionId(0),
            Command::Move {
                units: vec![scout],
                target,
            },
        )]);
        for _ in 0..28 * rise_core::TICKS_PER_SECOND {
            state.world.step(&[]);
        }
        assert_eq!(
            mission_target(&state.hud(), settlement),
            QuickSelect::IdleCitizen
        );
    }

    #[test]
    fn an_existing_barracks_is_selected_for_recruitment() {
        let mut state = MatchState::campaign(Chapter::Assembly, "Me");
        state.world.step(&[(
            FactionId(0),
            Command::Build {
                kind: BuildingKind::Barracks,
                tile: (11, 8),
            },
        )]);
        let (target, _, _) = defense(&state.hud());
        state.quick_select(target);
        assert_eq!(state.hud().selected_building, Some(BuildingKind::Barracks));
    }
}
