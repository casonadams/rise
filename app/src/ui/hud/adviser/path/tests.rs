use super::*;
use crate::{match_state::MatchState, skirmish::SoloSetup};
use rise_core::{Nation, Resources, UnitKind, sim::VictoryBid};

fn opening() -> HudState {
    MatchState::skirmish(17, "Home", SoloSetup::new(Nation::Rome)).hud()
}

fn target(h: &HudState, goal: Victory) -> Destination {
    Step::suggest(h, Some(goal)).destination
}

#[test]
fn tracking_points_to_real_actions_for_every_skirmish_rule() {
    let mut h = opening();
    h.resources = Resources::new(5000, 5000, 5000, 5000, 5000, 0);
    for rule in [
        VictoryRule::Standard,
        VictoryRule::Conquest,
        VictoryRule::Dominion,
        VictoryRule::Prestige,
    ] {
        h.standings.rules = rule;
        for goal in rule.paths() {
            let expected = match goal {
                Victory::Conquest => Some(Destination::Build(BuildingKind::Barracks)),
                Victory::Wonders | Victory::Science => Some(Destination::Study(
                    Milestone::Technology(TechTrack::Science, 1),
                )),
                Victory::Territory | Victory::Prestige => Some(Destination::Study(
                    Milestone::Technology(TechTrack::Civic, 1),
                )),
                Victory::Mission => None,
            };
            assert_eq!(Some(target(&h, goal)), expected, "{rule:?} {goal:?}");
        }
    }
}

#[test]
fn free_play_offers_trade_and_expansion_without_directing_the_player_to_attack() {
    let map = crate::skirmish::MapNumber::read("001242").unwrap();
    let plan = SoloSetup::new(Nation::Greece).free_play(map);
    let mut h = MatchState::free_play(plan, "Home").hud();
    h.resources = Resources::new(2000, 2000, 2000, 2000, 2000, 0);
    h.idle_citizens = 1;
    assert_eq!(
        target(&h, Victory::Conquest),
        Destination::Study(Milestone::Technology(TechTrack::Science, 1))
    );
    assert_eq!(
        target(&h, Victory::Territory),
        Destination::Study(Milestone::Technology(TechTrack::Civic, 1))
    );
    h.tech.civic = 1;
    h.tech.science = 1;
    h.cities = (2, 2);
    h.selection.villagers = 8;
    h.age = Age::Classical;
    assert_eq!(
        Step::suggest(&h, None).destination,
        Destination::Study(Milestone::Technology(TechTrack::Commerce, 1))
    );
    h.tech.commerce = 1;
    assert_eq!(
        Step::suggest(&h, None).destination,
        Destination::Build(BuildingKind::Market)
    );
    h.tech.civic = MAX_TECH_LEVEL;
    h.cities = (7, 7);
    h.standings.cities = 7;
    assert_eq!(
        target(&h, Victory::Territory),
        Destination::Study(Milestone::Era(Age::Medieval))
    );
    h.age = Age::Medieval;
    h.tech.military = 2;
    assert_eq!(
        target(&h, Victory::Territory),
        Destination::Build(BuildingKind::Fort)
    );
}

#[test]
fn city_advice_follows_the_actual_shortfall_builder_and_work_queue() {
    let mut h = opening();
    h.cities = (1, 2);
    h.tech.civic = 1;
    h.resources = Resources::default();
    let next = |h: &HudState| target(h, Victory::Territory);
    assert!(matches!(next(&h), Destination::Stock(_)));
    h.resources = h.catalog.price(BuildChoice::Building(BuildingKind::City));
    assert_eq!(
        next(&h),
        Destination::Select(QuickSelect::Building(BuildingKind::City))
    );
    h.catalog.incoming_citizens = 1;
    assert_eq!(next(&h), Destination::Queues);
    h.idle_citizens = 1;
    assert_eq!(next(&h), Destination::Build(BuildingKind::City));
    h.catalog.construction.push(BuildingKind::City);
    assert_eq!(next(&h), Destination::Queues);
}

#[test]
fn an_urgent_public_race_takes_priority_and_clearing_it_restores_the_path() {
    let mut h = opening();
    let original = target(&h, Victory::Science);
    for n in &mut h.standings.nations {
        n.bid = Some(VictoryBid {
            kind: Victory::Territory,
            remaining: if n.affiliation == Affiliation::Rival {
                30
            } else {
                45
            },
        });
    }
    let step = Step::suggest(&h, Some(Victory::Science));
    assert_eq!(step.destination, Destination::Territory);
    assert!(step.title.contains("Contest"));
    for n in &mut h.standings.nations {
        if n.affiliation == Affiliation::Rival {
            n.bid = None;
        }
    }
    assert!(Step::suggest(&h, None).title.contains("Protect"));
    for n in &mut h.standings.nations {
        n.bid = None;
    }
    assert_eq!(target(&h, Victory::Science), original);
}

#[test]
fn a_conquest_pin_visits_the_free_scout_until_a_rival_capital_is_charted() {
    use rise_core::{Command, EntityId, Order, Vec2};
    let mut state = MatchState::skirmish(7, "Home", SoloSetup::new(Nation::Rome));
    let owner = state.local_faction;
    let mut scout = state.world.idle_explorer(owner).unwrap().clone();
    let busy = scout.id;
    scout.id = EntityId(9999);
    state.world.units.insert(scout.id, scout.clone());
    state.world.step(&[(
        owner,
        Command::Move {
            units: vec![busy],
            target: Vec2::from_tile(18, 18),
        },
    )]);
    assert_ne!(state.world.units[&busy].order, Order::Idle);
    let suggestion = |state: &MatchState| {
        let mut h = state.hud();
        h.selection.army = 3;
        h.tech.military = 1;
        target(&h, Victory::Conquest)
    };
    if let Destination::Select(selection) = suggestion(&state) {
        state.quick_select(selection);
    }
    assert_eq!(state.selected, vec![scout.id]);
    let rival = state
        .world
        .buildings
        .values()
        .find(|b| b.owner != owner && b.kind == BuildingKind::City)
        .unwrap()
        .center();
    state.world.units.get_mut(&scout.id).unwrap().pos = rival;
    state.world.recompute_vision();
    assert_eq!(suggestion(&state), Destination::Select(QuickSelect::Army));
}

#[test]
fn the_adviser_counts_recruits_already_training() {
    let mut state = MatchState::skirmish(7, "Home", SoloSetup::new(Nation::Rome));
    state.quick_select(QuickSelect::Building(BuildingKind::City));
    state.queue_train(UnitKind::Citizen);
    state.plan_solo();
    let mut h = state.hud();
    h.tech.science = 1;
    h.tech.civic = 1;
    assert_eq!(h.catalog.incoming_citizens, 1);
    assert_eq!(Step::suggest(&h, None).destination, Destination::Queues);
    let barracks = state
        .world
        .buildings
        .values_mut()
        .find(|b| b.owner == state.local_faction && b.kind == BuildingKind::City)
        .unwrap();
    barracks.kind = BuildingKind::Barracks;
    barracks.queue.front_mut().unwrap().kind = UnitKind::Hoplite;
    let mut h = state.hud();
    h.selection.army = 2;
    assert_eq!(target(&h, Victory::Conquest), Destination::Queues);
}

#[test]
fn prestige_can_use_an_instant_wonder_without_a_city_project() {
    let mut h = opening();
    h.standings.rules = VictoryRule::Prestige;
    h.age = Age::Information;
    h.tech.civic = MAX_TECH_LEVEL;
    h.tech.military = MAX_TECH_LEVEL;
    h.tech.science = MAX_TECH_LEVEL;
    h.tech.commerce = MAX_TECH_LEVEL;
    h.catalog
        .wonders
        .entries
        .retain(|entry| entry.kind.spec().patronage.is_none());
    let step = Step::suggest(&h, Some(Victory::Prestige));
    assert_eq!(step.destination, Destination::Wonders);
    assert!(!step.detail.contains("city project"));
}

#[test]
fn only_the_player_holding_a_science_lead_can_be_advised_to_fund_a_spare_library() {
    let mut h = opening();
    h.age = Age::Information;
    h.tech.science = MAX_TECH_LEVEL;
    h.standings.libraries = SCIENCE_LIBRARIES;
    let timer = Some(VictoryBid {
        kind: Victory::Science,
        remaining: 600,
    });
    h.standings
        .nations
        .iter_mut()
        .find(|n| n.affiliation == Affiliation::Player)
        .unwrap()
        .bid = timer;
    let action = |state: &HudState| Step::suggest(state, Some(Victory::Science)).destination;
    h.resources = Resources::default();
    assert_eq!(action(&h), Destination::Territory);
    h.resources = h
        .catalog
        .price(BuildChoice::Building(BuildingKind::Library));
    assert_eq!(action(&h), Destination::Build(BuildingKind::Library));
    h.standings.libraries += 1;
    assert_eq!(action(&h), Destination::Territory);
    h.standings.libraries -= 1;
    for nation in &mut h.standings.nations {
        nation.bid = if nation.affiliation == Affiliation::Rival {
            timer
        } else {
            None
        };
    }
    assert_eq!(action(&h), Destination::Territory);
}
