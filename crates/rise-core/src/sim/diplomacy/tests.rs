use super::*;
use crate::{
    Age, BuildingKind, Command, EntityId, ManagementOrder, Maneuver, Nation, Order, UnitKind, Vec2,
    Visibility,
    sim::{
        AttritionState, CityStatus, Event, INCOME_SECONDS, Landscape, Opening, Skirmish,
        SupplyRate, TickReport,
    },
};

const HOME: FactionId = FactionId(0);
const AWAY: FactionId = FactionId(1);
const NORTH: FactionId = FactionId(2);

fn game() -> World {
    World::new_game(
        44,
        &[
            ("Home", Nation::Rome),
            ("Away", Nation::China),
            ("North", Nation::Japan),
        ],
        Skirmish::new(Landscape::Heartland, Opening::Classical),
    )
}

fn envoy(order: EnvoyOrder) -> Command {
    Command::Manage(ManagementOrder::Envoy(order))
}

fn offer(recipient: FactionId, terms: Accord) -> EnvoyOrder {
    EnvoyOrder::Offer { recipient, terms }
}

fn propose(world: &mut World, terms: Accord) -> Proposal {
    world.apply_command(HOME, &envoy(offer(AWAY, terms)));
    world.envoy(AWAY).unwrap().proposal
}

fn reply(proposal: Proposal, response: Response) -> Command {
    envoy(EnvoyOrder::Reply { proposal, response })
}

fn sign(world: &mut World, terms: Accord) -> Proposal {
    let p = propose(world, terms);
    world.apply_command(AWAY, &reply(p, Response::Accept));
    assert!(world.at_peace(HOME, AWAY));
    p
}

fn run(world: &mut World, ticks: u32) -> TickReport {
    assert!(ticks > 0);
    for _ in 1..ticks {
        world.step(&[]);
    }
    world.step(&[])
}

fn sent_to_both(report: &TickReport, event: PactEvent) {
    for owner in [HOME, AWAY] {
        assert!(
            report
                .events
                .iter()
                .any(|(f, e)| *f == owner && matches!(e,Event::Pact{event:t,..} if *t==event))
        );
    }
    assert!(
        !report
            .events
            .iter()
            .any(|(f, e)| *f == NORTH && matches!(e, Event::Pact { .. }))
    );
}

#[test]
fn rivals_can_negotiate_only_in_classical_free_for_all_games() {
    let mut w = game();
    let attempt = |w: &World, other| w.envoy_cost(HOME, offer(other, Accord::Truce));
    assert!(attempt(&w, AWAY).is_ok());
    for other in [HOME, FactionId(9)] {
        assert_eq!(attempt(&w, other), Err(EnvoyBlock::Unavailable));
    }
    w.factions.get_mut(&AWAY).unwrap().age = Age::Ancient;
    assert_eq!(attempt(&w, AWAY), Err(EnvoyBlock::PartnerNotReady));
    w.factions.get_mut(&HOME).unwrap().age = Age::Ancient;
    assert_eq!(attempt(&w, NORTH), Err(EnvoyBlock::Classical));
    let mut teams = game();
    teams.settings.teams = Teams::TwoSides;
    assert_eq!(attempt(&teams, AWAY), Err(EnvoyBlock::Unavailable));
    let mut defeated = game();
    defeated.eliminate(AWAY);
    assert_eq!(attempt(&defeated, AWAY), Err(EnvoyBlock::Unavailable));
}

#[test]
fn simultaneous_offers_reserve_one_seat_and_an_old_or_forged_reply_cannot_sign() {
    let mut w = game();
    let treasury = w.factions[&HOME].resources;
    w.step(&[
        (HOME, envoy(offer(AWAY, Accord::Trade))),
        (NORTH, envoy(offer(AWAY, Accord::Truce))),
    ]);
    let p = w.envoy(HOME).unwrap().proposal;
    assert_eq!(w.envoy(NORTH), None);
    assert_eq!(p.partner(AWAY), Some(HOME));
    assert_eq!(
        w.factions[&HOME].resources.food,
        treasury.food - Accord::Trade.deposit().food
    );
    let before = w.checksum();
    for actor in [HOME, NORTH, FactionId(99)] {
        w.apply_command(actor, &reply(p, Response::Accept));
    }
    w.apply_command(
        AWAY,
        &reply(
            Proposal {
                terms: Accord::Truce,
                ..p
            },
            Response::Accept,
        ),
    );
    w.apply_command(AWAY, &reply(p, Response::Withdraw));
    assert_eq!(w.checksum(), before);
    sent_to_both(
        &w.apply_command(AWAY, &reply(p, Response::Decline)),
        PactEvent::Declined,
    );
    assert_eq!(w.factions[&HOME].resources, treasury);
    assert_eq!(
        w.envoy_cost(AWAY, offer(HOME, Accord::Trade)),
        Err(EnvoyBlock::Cooling(RETRY_SECONDS))
    );
    run(&mut w, RETRY_SECONDS * TICKS_PER_SECOND);
    let newer = propose(&mut w, Accord::Trade);
    w.apply_command(AWAY, &reply(p, Response::Accept));
    assert_ne!(p, newer);
    assert!(w.hostile(HOME, AWAY));
    assert_eq!(w.envoy(HOME).unwrap().proposal, newer);
}

#[test]
fn expired_or_recalled_offers_refund_exactly_once_without_income() {
    for response in [None, Some(Response::Withdraw), Some(Response::Decline)] {
        let mut w = game();
        let mut control = w.clone();
        let p = propose(&mut w, Accord::Scholars);
        assert!(w.factions[&HOME].resources.wealth < control.factions[&HOME].resources.wealth);
        if let Some(answer) = response {
            let actor = if answer == Response::Withdraw {
                HOME
            } else {
                AWAY
            };
            w.apply_command(actor, &reply(p, answer));
        }
        let report = run(&mut w, ANSWER_SECONDS * TICKS_PER_SECOND);
        run(&mut control, ANSWER_SECONDS * TICKS_PER_SECOND);
        if response.is_none() {
            sent_to_both(&report, PactEvent::Unanswered);
        }
        w.apply_command(HOME, &reply(p, Response::Withdraw));
        assert_eq!(
            w.factions[&HOME].resources,
            control.factions[&HOME].resources
        );
        assert_eq!(w.commerce_income(HOME), control.commerce_income(HOME));
        assert!(w.hostile(HOME, AWAY));
        assert!(w.envoy(HOME).is_none());
    }
}

#[test]
fn the_recipient_must_meet_the_price_and_can_decline_even_if_bankrupt() {
    let mut w = game();
    let starting = w.factions[&HOME].resources;
    w.factions.get_mut(&AWAY).unwrap().resources.wealth = 0;
    let p = propose(&mut w, Accord::Scholars);
    let answer = EnvoyOrder::Reply {
        proposal: p,
        response: Response::Accept,
    };
    assert_eq!(w.envoy_cost(AWAY, answer), Err(EnvoyBlock::TooExpensive));
    w.apply_command(AWAY, &envoy(answer));
    assert!(w.hostile(HOME, AWAY));
    w.apply_command(AWAY, &reply(p, Response::Decline));
    assert_eq!(w.factions[&HOME].resources, starting);
}

#[test]
fn peace_cancels_targeted_attacks_and_suspends_border_damage_but_grants_no_vision() {
    let mut w = game();
    let at = Vec2::from_tile(10, 9);
    let guard = w.spawn_unit(HOME, UnitKind::Hoplite, at);
    let visitor = w.spawn_unit(AWAY, UnitKind::Hoplite, at);
    w.spawn_building(HOME, BuildingKind::Fort, (10, 10));
    w.allegiance_complete.insert(HOME);
    w.recompute_vision();
    let attack = Command::Attack {
        units: vec![guard],
        target: visitor,
    };
    w.apply_command(HOME, &attack);
    assert_eq!(w.units[&guard].order, Order::Attack(visitor));
    sign(&mut w, Accord::Truce);
    assert_eq!(w.units[&guard].order, Order::Idle);
    assert!(!w.allied(HOME, AWAY));
    assert!(w.hostile(HOME, NORTH));
    assert_eq!(
        w.attrition_field().status(&w.units[&visitor]),
        AttritionState::Safe
    );
    assert_eq!(w.border_threat(HOME), None);
    for order in [
        attack,
        Command::assign(vec![guard], Maneuver::Hold),
        Command::AttackMove {
            units: vec![guard],
            target: at,
        },
    ] {
        w.apply_command(HOME, &order);
        for _ in 0..2 * TICKS_PER_SECOND {
            assert!(w.step(&[]).strikes.is_empty());
        }
    }
    let (x, y) = w.buildings[&w.capitals[&AWAY]].tile;
    assert_eq!(w.visibility_at(HOME, x, y), Visibility::Unexplored);
    let north = w.spawn_unit(NORTH, UnitKind::Hoplite, at);
    w.recompute_vision();
    assert_eq!(w.border_threat(HOME).unwrap().id, north);
    assert_eq!(
        w.attrition_field().status(&w.units[&north]),
        AttritionState::Exposed
    );
}

fn invader(world: &mut World, city: EntityId) -> EntityId {
    let at = world.buildings[&city].center();
    world.spawn_unit(AWAY, UnitKind::Hoplite, at)
}

#[test]
fn peace_never_hands_over_a_breached_city_and_occupiers_cannot_freeze_seizures() {
    let mut w = game();
    let city = w.capitals[&HOME];
    let mut conquest = w.clone();
    sign(&mut w, Accord::Truce);
    w.breach_city(city);
    invader(&mut w, city);
    w.step(&[]);
    assert_eq!(w.city_status(city), Some(CityStatus::Breached));
    let home = w.spawn_unit(HOME, UnitKind::Hoplite, w.buildings[&city].center());
    w.step(&[]);
    assert_eq!(w.city_status(city), Some(CityStatus::Secure));
    assert!(w.units.contains_key(&home));
    let p = propose(&mut conquest, Accord::Truce);
    conquest.breach_city(city);
    invader(&mut conquest, city);
    conquest.step(&[]);
    assert!(matches!(
        conquest.city_status(city),
        Some(CityStatus::Occupied { occupier: AWAY, .. })
    ));
    let accept = EnvoyOrder::Reply {
        proposal: p,
        response: Response::Accept,
    };
    assert_eq!(conquest.envoy_cost(AWAY, accept), Err(EnvoyBlock::Conflict));
}

#[test]
fn each_capital_receives_the_stated_treaty_yield_through_the_normal_income_ledger() {
    for terms in [Accord::Trade, Accord::Scholars] {
        let mut w = game();
        for side in w.factions.values_mut() {
            side.tech.commerce = 4;
        }
        let mut baseline = w.clone();
        sign(&mut w, terms);
        let (resource, amount) = terms.output().unwrap();
        for player in [HOME, AWAY] {
            let city = w.capitals[&player];
            let source = w
                .income_sources(player, resource)
                .find(|s| s.id == city)
                .unwrap();
            let regular = baseline
                .income_sources(player, resource)
                .find(|s| s.id == city)
                .map_or(Some(0), |s| match s.rate {
                    SupplyRate::Regular(base) => Some(base),
                    SupplyRate::Gathering | SupplyRate::Starting => None,
                })
                .expect("capital income should be steady");
            assert_eq!(source.rate, SupplyRate::Regular(regular + amount));
        }
        for world in [&mut w, &mut baseline] {
            run(world, INCOME_SECONDS as u32 * TICKS_PER_SECOND);
        }
        for owner in [HOME, AWAY] {
            let earned = |world: &World| world.commerce_income(owner)[resource as usize].earned;
            assert_eq!(earned(&w) - earned(&baseline), amount);
            assert_eq!(
                w.factions[&owner].resources.amount(resource)
                    - baseline.factions[&owner].resources.amount(resource),
                amount
            );
        }
    }
}

#[test]
fn warnings_and_expiration_survive_a_snapshot_and_never_end_a_duel_as_allies() {
    let mut w = game();
    w.eliminate(NORTH);
    sign(&mut w, Accord::Trade);
    let ticks = PACT_SECONDS * TICKS_PER_SECOND;
    let notice = PACT_NOTICE * TICKS_PER_SECOND;
    let warning = run(&mut w, ticks - notice);
    sent_to_both(&warning, PactEvent::Expiring);
    assert!(w.winner.is_none());
    let mut peer: World = postcard::from_bytes(&postcard::to_allocvec(&w).unwrap()).unwrap();
    for _ in 0..notice - 1 {
        assert_eq!(w.step(&[]), peer.step(&[]));
        assert!(!w.hostile(AWAY, HOME));
    }
    sent_to_both(&w.step(&[]), PactEvent::Ended);
    peer.step(&[]);
    assert_eq!(w.checksum(), peer.checksum());
    assert!(w.hostile(AWAY, HOME));
    assert_eq!(
        w.envoy_cost(HOME, offer(AWAY, Accord::Truce)),
        Err(EnvoyBlock::Cooling(RENEW_SECONDS))
    );
}

#[test]
fn elimination_releases_the_envoy_and_reimburses_the_surviving_sender() {
    let mut w = game();
    let bank = w.factions[&HOME].resources;
    propose(&mut w, Accord::Trade);
    w.eliminate(AWAY);
    assert_eq!(w.factions[&HOME].resources, bank);
    assert!(w.envoy(HOME).is_none());
    assert!(w.envoy_cost(HOME, offer(NORTH, Accord::Trade)).is_ok());
}

#[test]
fn excess_trade_pact_income_is_withheld_and_reported_at_the_commerce_cap() {
    let mut w = game();
    let mut control = w.clone();
    sign(&mut w, Accord::Trade);
    let wealth = ResourceKind::Wealth as usize;
    let initial = w.factions[&HOME].resources.wealth;
    for world in [&mut w, &mut control] {
        run(world, INCOME_SECONDS as u32 * TICKS_PER_SECOND);
    }
    let income = w.commerce_income(HOME)[wealth];
    assert_eq!(Some(income.earned), income.limit);
    assert!(income.capped && income.withheld > 0);
    assert_eq!(
        income.earned + income.withheld,
        control.commerce_income(HOME)[wealth].earned + Accord::Trade.output().unwrap().1
    );
    assert_eq!(w.factions[&HOME].resources.wealth, initial + income.earned);
}

fn decision(w: &World, owner: FactionId) -> Option<EnvoyOrder> {
    crate::ai::decide_commands(w, owner)
        .into_iter()
        .find_map(|c| {
            if let Command::Manage(ManagementOrder::Envoy(order)) = c {
                Some(order)
            } else {
                None
            }
        })
}

#[test]
fn a_rival_considers_proposals_and_declines_unaffordable_terms() {
    for (wealth, response) in [(300, Response::Accept), (0, Response::Decline)] {
        let mut w = game();
        w.factions.get_mut(&AWAY).unwrap().resources.wealth = wealth;
        let proposal = propose(&mut w, Accord::Scholars);
        assert!(decision(&w, AWAY).is_none());
        run(&mut w, 4 * TICKS_PER_SECOND);
        assert_eq!(
            decision(&w, AWAY),
            Some(EnvoyOrder::Reply { proposal, response })
        );
    }
}

#[test]
fn rival_diplomacy_only_finds_partners_through_exploration() {
    let mut w = game();
    w.tick = Tick(u64::from(150 * TICKS_PER_SECOND));
    assert_eq!(decision(&w, HOME), None);
    let target = w.buildings[&w.capitals[&AWAY]].center();
    w.spawn_unit(HOME, UnitKind::Scout, target);
    w.recompute_vision();
    assert_eq!(decision(&w, HOME), Some(offer(AWAY, Accord::Trade)));
}

#[test]
fn signing_during_paused_planning_delivers_all_three_income_windows() {
    let mut w = game();
    let mut control = w.clone();
    sign(&mut w, Accord::Scholars);
    let duration = PACT_SECONDS * TICKS_PER_SECOND;
    for state in [&mut w, &mut control] {
        run(state, duration);
    }
    let bonus = Accord::Scholars.output().unwrap().1 * PACT_SECONDS as i32 / INCOME_SECONDS as i32;
    for id in [HOME, AWAY] {
        assert_eq!(
            w.factions[&id].resources.knowledge - control.factions[&id].resources.knowledge,
            bonus
        );
    }
}
