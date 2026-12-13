use super::*;
use crate::sim::{AttritionState, CityStatus, PRESTIGE_SECONDS, Skirmish, Victory, VictoryRule};
use crate::{
    Age, BuildingKind, Command, ManagementOrder, Maneuver, Nation, Order, TICKS_PER_SECOND, Tick,
    UnitKind, Vec2, Visibility,
};

const HOME: FactionId = FactionId(0);
const AWAY: FactionId = FactionId(1);
const ALLY: FactionId = FactionId(2);
const RIVAL: FactionId = FactionId(3);

fn match_with(victory: VictoryRule) -> World {
    let mut w = World::new_game(
        31,
        &[
            ("Home", Nation::Rome),
            ("Away", Nation::China),
            ("Blue", Nation::Greece),
            ("Red", Nation::Persia),
        ],
        Skirmish {
            teams: Teams::TwoSides,
            victory,
            ..Skirmish::default()
        },
    );
    w.units.clear();
    w.recompute_vision();
    w
}

#[test]
fn teammates_share_live_scouting_but_keep_separate_control() {
    let mut w = match_with(VictoryRule::Standard);
    let pos = Vec2::from_tile(29, 29);
    let scout = w.spawn_unit(ALLY, UnitKind::Scout, pos);
    w.recompute_vision();
    assert_eq!(w.visibility_at(HOME, 29, 29), Visibility::Visible);
    assert_eq!(w.visibility_at(AWAY, 29, 29), Visibility::Unexplored);
    w.apply_command(
        HOME,
        &Command::Move {
            units: vec![scout],
            target: Vec2::from_tile(33, 11),
        },
    );
    assert_eq!(w.units[&scout].order, Order::Idle);
    w.units.remove(&scout);
    w.recompute_vision();
    assert_eq!(w.visibility_at(HOME, 29, 29), Visibility::Explored);
    let fresh = w.rematch();
    assert_eq!(w.settings(), fresh.settings());
    assert!(fresh.allied(HOME, ALLY));
}

#[test]
fn alliances_cover_automatic_and_direct_orders_forts_and_supplies() {
    let mut w = match_with(VictoryRule::Standard);
    let pos = Vec2::from_tile(9, 9);
    let guard = w.spawn_unit(HOME, UnitKind::Hoplite, pos);
    let friend = w.spawn_unit(ALLY, UnitKind::Slinger, pos);
    w.spawn_building(HOME, BuildingKind::Fort, (10, 10));
    w.allegiance_complete.insert(HOME);
    w.allegiance_complete.insert(AWAY);
    w.recompute_vision();
    assert_eq!(
        w.attrition_field().status(&w.units[&friend]),
        AttritionState::Safe
    );
    assert!(w.border_threat(HOME).is_none());
    let orders = [
        Command::assign(vec![guard], Maneuver::Hold),
        Command::Attack {
            units: vec![guard],
            target: friend,
        },
        Command::AttackMove {
            units: vec![guard],
            target: pos,
        },
    ];
    for order in orders {
        w.apply_command(HOME, &order);
        for _ in 0..40 {
            assert!(w.step(&[]).strikes.is_empty());
        }
    }
    let abroad = w.buildings[&w.capitals[&AWAY]].center();
    w.units.get_mut(&friend).unwrap().pos = abroad;
    assert_eq!(
        w.attrition_field().status(&w.units[&friend]),
        AttritionState::Exposed
    );
    w.spawn_unit(HOME, UnitKind::SupplyWagon, abroad);
    assert_eq!(
        w.attrition_field().status(&w.units[&friend]),
        AttritionState::Supplied
    );
}

#[test]
fn relief_restores_an_allied_capital_even_after_annexation() {
    let mut w = match_with(VictoryRule::Standard);
    let city = w.capitals[&HOME];
    let pos = w.buildings[&city].center();
    w.breach_city(city);
    let invader = w.spawn_unit(AWAY, UnitKind::Hoplite, pos);
    w.step_captures();
    for _ in 0..crate::sim::capture::ASSIMILATION_TICKS {
        w.step_captures();
    }
    assert_eq!(w.buildings[&city].owner, AWAY);
    w.units.remove(&invader);
    w.breach_city(city);
    w.spawn_unit(ALLY, UnitKind::Hoplite, pos);
    w.step_captures();
    assert_eq!(w.buildings[&city].owner, HOME);
    assert_eq!(w.city_status(city), Some(CityStatus::Secure));
    assert_eq!(w.capital_sieges().count(), 0);
}

#[test]
fn relief_units_combine_without_restarting_their_sides_siege() {
    let mut w = match_with(VictoryRule::Standard);
    let city = w.capitals[&HOME];
    let pos = w.buildings[&city].center();
    w.breach_city(city);
    w.spawn_unit(HOME, UnitKind::Hoplite, pos);
    let first = w.spawn_unit(AWAY, UnitKind::Hoplite, pos);
    w.spawn_unit(RIVAL, UnitKind::Cavalry, pos);
    w.step_captures();
    let siege = w.capital_sieges().next().unwrap();
    assert_eq!(siege.occupier, AWAY);
    w.units.remove(&first);
    w.spawn_unit(RIVAL, UnitKind::Slinger, pos);
    w.step_captures();
    let later = w.capital_sieges().next().unwrap();
    assert_eq!(later.occupier, AWAY);
    assert_eq!(later.remaining_ticks, siege.remaining_ticks - 1);
}

#[test]
fn aid_moves_existing_goods_only_once_when_orders_exhaust_the_sender() {
    let mut w = match_with(VictoryRule::Standard);
    w.factions.get_mut(&HOME).unwrap().resources.timber = AID_SIZE;
    let stock = w.factions[&ALLY].resources.timber;
    for (id, kind) in [
        (HOME, ResourceKind::Timber),
        (AWAY, ResourceKind::Timber),
        (ALLY, ResourceKind::Knowledge),
        (FactionId(88), ResourceKind::Timber),
    ] {
        let before = w.checksum();
        w.apply_command(
            HOME,
            &Command::Manage(ManagementOrder::Aid {
                recipient: id,
                resource: kind,
            }),
        );
        assert_eq!(before, w.checksum());
    }
    let aid = Command::Manage(ManagementOrder::Aid {
        recipient: ALLY,
        resource: ResourceKind::Timber,
    });
    w.step(&[(HOME, aid.clone()), (HOME, aid)]);
    assert_eq!(w.factions[&HOME].resources.timber, 0);
    assert_eq!(w.factions[&ALLY].resources.timber, stock + AID_SIZE);
}

#[test]
fn special_rules_ignore_a_science_lead_and_allow_allied_conquest() {
    for mode in [
        VictoryRule::Conquest,
        VictoryRule::Prestige,
        VictoryRule::Dominion,
    ] {
        let mut w = match_with(mode);
        let f = w.factions.get_mut(&HOME).unwrap();
        f.age = Age::Information;
        f.tech.science = crate::MAX_TECH_LEVEL;
        for i in 0..crate::sim::SCIENCE_LIBRARIES {
            w.spawn_building(HOME, BuildingKind::Library, (4 + i as i32, 12));
        }
        w.step(&[]);
        assert_eq!(w.victory_bids().count(), 0);
        w.eliminate(AWAY);
        w.step(&[]);
        assert_eq!(w.winner, None);
        w.eliminate(RIVAL);
        w.step(&[]);
        assert_eq!(w.victory_method(), Some(Victory::Conquest));
        assert!(w.won(HOME) && w.won(ALLY) && !w.won(RIVAL));
    }
}

#[test]
fn prestige_scores_the_team_at_the_deadline_not_a_tick_early() {
    let mut w = match_with(VictoryRule::Prestige);
    w.factions.get_mut(&HOME).unwrap().tech.science = crate::MAX_TECH_LEVEL;
    for owner in [AWAY, RIVAL] {
        w.factions.get_mut(&owner).unwrap().age = Age::Industrial;
    }
    assert!(w.side_prestige(AWAY) > w.side_prestige(HOME));
    w.tick = Tick(u64::from(PRESTIGE_SECONDS * TICKS_PER_SECOND) - 2);
    w.step(&[]);
    assert_eq!(w.winner, None);
    assert_eq!(w.prestige_time_left(), Some(1));
    w.step(&[]);
    assert_eq!(w.victory_method(), Some(Victory::Prestige));
    assert!(w.won(AWAY) && w.won(RIVAL) && !w.won(HOME));
}

#[test]
fn dominion_pools_districts_into_one_countdown_for_the_side() {
    let mut w = match_with(VictoryRule::Dominion);
    for (side, x) in [(HOME, 13), (ALLY, 44)] {
        w.factions.get_mut(&side).unwrap().tech.civic = crate::MAX_TECH_LEVEL;
        w.spawn_building(side, BuildingKind::City, (x, 28));
        w.spawn_building(side, BuildingKind::Fort, (x, 41));
    }
    w.recompute_borders();
    w.step(&[]);
    assert!(w.territory_percent(HOME) < crate::sim::TERRITORY_THRESHOLD);
    assert!(w.territory_percent(ALLY) < crate::sim::TERRITORY_THRESHOLD);
    assert!(
        w.side_territory(HOME) >= crate::sim::TERRITORY_THRESHOLD,
        "{}%",
        w.side_territory(HOME)
    );
    let bids: Vec<_> = w
        .victory_bids()
        .map(|(owner, bid)| (owner, bid.kind))
        .collect();
    assert_eq!(bids, [(HOME, Victory::Territory)]);
    for _ in 1..crate::sim::VICTORY_HOLD_SECONDS * TICKS_PER_SECOND {
        w.step(&[]);
    }
    assert!(w.won(HOME) && w.won(ALLY) && !w.won(AWAY));
}

#[test]
fn a_late_army_can_bypass_a_frontier_city_and_keep_scouting() {
    let mut w = match_with(VictoryRule::Conquest);
    let city = w
        .buildings
        .values()
        .find(|b| b.owner == AWAY && w.is_capital(b.id))
        .unwrap()
        .center();
    w.spawn_building(AWAY, BuildingKind::City, (27, 27));
    w.factions.get_mut(&HOME).unwrap().age = Age::Information;
    let scout = w.spawn_unit(HOME, UnitKind::Scout, city);
    w.recompute_vision();
    w.units.get_mut(&scout).unwrap().pos = Vec2::from_tile(27, 28);
    for _ in 0..18 {
        w.spawn_unit(HOME, UnitKind::Hoplite, Vec2::from_tile(10, 10));
    }
    w.recompute_vision();
    let commands = crate::ai::decide_commands(&w, HOME);
    assert!(commands.iter().any(
        |c| matches!(c,Command::AttackMove {units,target} if units.len()>=12 && *target==city)
    ));
    for cmd in &commands {
        w.apply_command(HOME, cmd);
    }
    assert_ne!(w.units[&scout].order, Order::Idle);
}

#[test]
fn allies_reinforce_an_occupied_capital_instead_of_leaving_the_owner_alone() {
    let mut w = match_with(VictoryRule::Standard);
    let city = w.capitals[&HOME];
    let pos = w.buildings[&city].center();
    w.breach_city(city);
    let enemy = w.spawn_unit(AWAY, UnitKind::Hoplite, pos);
    let reserve = w.spawn_unit(ALLY, UnitKind::Hoplite, Vec2::from_tile(19, 11));
    w.step_captures();
    w.recompute_vision();
    let orders = crate::ai::decide_commands(&w, ALLY);
    assert!(orders.iter().any(|cmd|
        matches!(cmd, Command::Attack{units,target} if *target==enemy && units.contains(&reserve)) ||
        matches!(cmd, Command::AttackMove{units,target} if *target==pos && units.contains(&reserve))));
}

#[test]
fn allies_can_supply_a_shortage_without_gifting_their_last_resources() {
    let mut w = match_with(VictoryRule::Standard);
    let give = |w: &World| {
        crate::ai::decide_commands(w, HOME)
            .into_iter()
            .find(|cmd| matches!(cmd, Command::Manage(ManagementOrder::Aid { .. })))
    };
    w.factions.get_mut(&ALLY).unwrap().resources.timber = 5;
    w.factions.get_mut(&HOME).unwrap().resources.timber = 620;
    assert!(give(&w).is_none());
    w.tick = Tick(30 * u64::from(TICKS_PER_SECOND));
    let gift = give(&w).unwrap();
    let report = w.step(&[(HOME, gift)]);
    assert_eq!(
        report.events,
        [(
            HOME,
            crate::sim::Event::Aid {
                recipient: ALLY,
                resource: ResourceKind::Timber
            }
        )]
    );
    assert_eq!(w.factions[&ALLY].resources.timber, 5 + AID_SIZE);
    w.tick = Tick(60 * u64::from(TICKS_PER_SECOND));
    w.factions.get_mut(&ALLY).unwrap().resources.timber = 15;
    w.factions.get_mut(&HOME).unwrap().resources.timber = 2 * AID_SIZE;
    assert!(give(&w).is_none());
}

use crate::sim::{REQUEST_INTERVAL, REQUEST_SECONDS, RequestKind, TeamOrder};

fn request(kind: RequestKind, tile: (i32, i32)) -> Command {
    TeamOrder::Request { kind, tile }.command()
}

#[test]
fn requests_respect_team_membership_map_bounds_cooldown_and_expiry() {
    let home = request(RequestKind::Defend, (8, 8));
    let mut solo = World::new_skirmish(31, &["Solo", "Opponent"]);
    solo.apply_command(HOME, &home);
    assert!(solo.team_requests(HOME).next().is_none());
    let mut world = match_with(VictoryRule::Standard);
    for tile in [(-1, 8), (8, world.map.height), (world.map.width, 8)] {
        world.apply_command(HOME, &request(RequestKind::Scout, tile));
        assert_eq!(world.request_cooldown(HOME), 0);
    }
    world.apply_command(HOME, &home);
    let first = world.team_requests(ALLY).next().unwrap().id;
    assert_eq!(world.request_cooldown(HOME), REQUEST_INTERVAL);
    assert_eq!(world.team_requests(AWAY).count(), 0);
    let replace = request(RequestKind::Advance, (28, 35));
    world.apply_command(HOME, &replace);
    assert_eq!(world.team_requests(HOME).next().unwrap().id, first);
    for _ in 0..REQUEST_INTERVAL * TICKS_PER_SECOND {
        world.step(&[]);
    }
    world.apply_command(HOME, &replace);
    let second = world.team_requests(ALLY).next().unwrap();
    assert_eq!(second.tile, (28, 35));
    assert_ne!(second.id, first);
    let id = world.spawn_unit(ALLY, UnitKind::Slinger, Vec2::from_tile(14, 8));
    world.apply_command(ALLY, &TeamOrder::Answer(first).command());
    assert_eq!(world.units[&id].order, Order::Idle);
    for _ in 1..REQUEST_SECONDS * TICKS_PER_SECOND {
        world.step(&[]);
    }
    assert_eq!(
        world
            .team_requests(ALLY)
            .next()
            .unwrap()
            .remaining(world.tick),
        1
    );
    world.step(&[]);
    assert_eq!(world.team_requests(ALLY).count(), 0);
}

#[test]
fn an_answer_sends_only_the_nearest_available_reserves_once() {
    let mut world = match_with(VictoryRule::Standard);
    let soldiers: Vec<_> = (0..6)
        .map(|n| world.spawn_unit(ALLY, UnitKind::Hoplite, Vec2::from_tile(18 + n, 20)))
        .collect();
    let other = world.spawn_unit(AWAY, UnitKind::Hoplite, Vec2::from_tile(22, 22));
    world.apply_command(ALLY, &Command::assign(vec![soldiers[5]], Maneuver::Hold));
    world.apply_command(HOME, &request(RequestKind::Defend, (36, 20)));
    let id = world.team_requests(ALLY).next().unwrap().id;
    let order = TeamOrder::Answer(id).command();
    world.apply_command(AWAY, &order);
    assert_eq!(world.units[&other].order, Order::Idle);
    assert_eq!(
        world.response_force(ALLY, id),
        vec![soldiers[4], soldiers[3], soldiers[2]]
    );
    world.apply_command(ALLY, &order);
    assert_eq!(world.team_requests(HOME).next().unwrap().dispatched(), 3);
    assert!(world.response_force(ALLY, id).is_empty());
    world.apply_command(ALLY, &order);
    for &u in &soldiers[2..5] {
        assert!(matches!(world.units[&u].order, Order::AttackMove { .. }));
    }
    assert_eq!(world.units[&soldiers[1]].order, Order::Idle);
    assert_eq!(
        world.units[&soldiers[5]].order,
        Order::Duty(crate::Duty::Holding)
    );
}

#[test]
fn an_ai_ally_scouts_on_request_but_wont_use_a_signal_to_bypass_opening_peace() {
    use crate::ai::{Difficulty, decide_at_difficulty};
    for kind in [
        RequestKind::Scout,
        RequestKind::Defend,
        RequestKind::Advance,
    ] {
        let mut world = match_with(VictoryRule::Standard);
        let pos = Vec2::from_tile(6, 9);
        let scout = world.spawn_unit(ALLY, UnitKind::Scout, pos);
        for _ in 0..6 {
            world.spawn_unit(ALLY, UnitKind::Slinger, pos);
        }
        world.recompute_vision();
        world.apply_command(HOME, &request(kind, (27, 27)));
        let id = world.team_requests(ALLY).next().unwrap().id;
        let reply = TeamOrder::Answer(id).command();
        let orders = decide_at_difficulty(&world, ALLY, Difficulty::Relaxed);
        assert_eq!(orders.contains(&reply), kind == RequestKind::Scout);
        if kind == RequestKind::Scout {
            world.apply_command(ALLY, &reply);
            assert_eq!(
                world.units[&scout].order,
                Order::MoveTo(Vec2::from_tile(27, 27))
            );
        } else {
            world.tick = Tick(u64::from(
                Difficulty::Relaxed.opening_seconds() * TICKS_PER_SECOND,
            ));
            world.apply_command(HOME, &request(kind, (27, 27)));
            let new_id = world.team_requests(ALLY).next().unwrap().id;
            assert!(
                decide_at_difficulty(&world, ALLY, Difficulty::Relaxed)
                    .contains(&TeamOrder::Answer(new_id).command())
            );
        }
    }
}
