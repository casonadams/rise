use crate::{
    Age, BuildingKind, Command, FactionId, Resources, TICKS_PER_SECOND, WonderKind, World,
};

const HOME: FactionId = FactionId(0);
const CLOCK: WonderKind = WonderKind::MeridianClock;

fn laboratory() -> World {
    let mut world = World::new_skirmish(222, &["West", "East"]);
    for f in world.factions.values_mut() {
        f.resources = Resources::new(5000, 5000, 5000, 5000, 5000, 5000);
        f.age = Age::Information;
    }
    world
}

fn nearby_site(world: &World, owner: FactionId, kind: BuildingKind) -> (i32, i32) {
    let home = world
        .buildings
        .values()
        .find(|b| b.owner == owner && world.is_capital(b.id))
        .unwrap()
        .id;
    let (x, y) = world.buildings[&home].tile;
    (x - 4..=x + 4)
        .flat_map(|a| (y - 4..=y + 4).map(move |b| (a, b)))
        .find(|&tile| {
            world.can_place_building(owner, kind, tile)
                && world.economic_city_for(owner, kind, tile) == Some(home)
        })
        .unwrap()
}

fn build(world: &mut World, owner: FactionId, kind: WonderKind) -> (i32, i32) {
    let tile = nearby_site(world, owner, BuildingKind::Wonder);
    assert!(world.can_build_wonder(owner, kind, tile));
    world.apply_command(owner, &Command::BuildWonder { kind, tile });
    tile
}

#[test]
fn a_commission_is_paid_and_reserved_now_but_earns_nothing_until_finished() {
    let mut world = laboratory();
    let mut paid = world.factions[&HOME].resources;
    assert!(paid.spend(CLOCK.spec().cost));
    let tile = build(&mut world, HOME, CLOCK);
    assert_eq!(world.wonder_points(HOME), 0);
    assert_eq!(world.factions[&HOME].resources, paid);
    assert!(!world.can_place_building(HOME, BuildingKind::Farm, tile));
    let second = nearby_site(&world, HOME, BuildingKind::Wonder);
    assert!(!world.can_build_wonder(HOME, WonderKind::SilkCourt, second));
    world.apply_command(
        HOME,
        &Command::BuildWonder {
            kind: WonderKind::SilkCourt,
            tile: second,
        },
    );
    assert_eq!(world.factions[&HOME].resources, paid);
    for _ in 0..84 * TICKS_PER_SECOND - 1 {
        world.step(&[]);
    }
    assert_eq!(world.wonder_points(HOME), 0);
    world.step(&[]);
    assert_eq!(world.wonder_points(HOME), CLOCK.spec().points);
    assert_eq!(
        world
            .buildings
            .values()
            .filter(|b| b.wonder == Some(CLOCK))
            .count(),
        1
    );
}

use super::{WonderBlock, WonderEvent};
use crate::{
    EntityId, ResourceKind,
    sim::{Event, SupplyRate},
};

const EAST: FactionId = FactionId(1);
fn advance(w: &mut World, seconds: u32) {
    for _ in 0..seconds * TICKS_PER_SECOND {
        w.step(&[]);
    }
}

fn tower(world: &mut World, owner: FactionId) -> EntityId {
    let tile = nearby_site(world, owner, BuildingKind::Watchtower);
    world.spawn_building(owner, BuildingKind::Watchtower, tile)
}

#[test]
fn a_late_bid_can_win_with_city_support_and_the_runner_up_recovers_every_payment() {
    let mut w = laboratory();
    tower(&mut w, EAST);
    tower(&mut w, EAST);
    let losing_tile = build(&mut w, HOME, CLOCK);
    advance(&mut w, 4);
    assert_eq!(w.wonder_project(HOME).unwrap().forecast.seconds, 80);
    build(&mut w, EAST, CLOCK);
    let rival = w.wonder_project(EAST).unwrap();
    assert_eq!(rival.forecast.sponsors, 1);
    assert_eq!(rival.forecast.seconds, 70);
    advance(&mut w, 69);
    for _ in 1..TICKS_PER_SECOND {
        w.step(&[]);
    }
    let mut control = w.clone();
    control.commissions.clear();
    control.step(&[]);
    let mut full_refund = control.factions[&HOME].resources;
    full_refund.refund(CLOCK.spec().cost);
    let report = w.step(&[]);
    assert_eq!(w.factions[&HOME].resources, full_refund);
    assert_eq!(w.wonder_owner(CLOCK), Some(EAST));
    assert!(w.wonder_project(HOME).is_none() && w.wonder_project(EAST).is_none());
    assert!(
        report
            .events
            .contains(&(HOME, Event::Wonder(CLOCK, WonderEvent::LostRace)))
    );
    assert!(w.can_place_building(HOME, BuildingKind::Farm, losing_tile));
    assert_eq!(
        w.check_wonder(HOME, CLOCK, losing_tile),
        Err(WonderBlock::Taken)
    );
}

#[test]
fn an_exact_tie_resolves_by_faction_order_and_distinct_races_can_finish_together() {
    for kind in [CLOCK, WonderKind::SilkCourt] {
        let mut w = laboratory();
        build(&mut w, EAST, kind);
        build(&mut w, HOME, CLOCK);
        advance(&mut w, 84);
        assert_eq!(w.wonder_owner(CLOCK), Some(HOME));
        assert_eq!(
            w.wonder_points(EAST),
            if kind == CLOCK { 0 } else { kind.spec().points }
        );
        assert_eq!(w.wonder_project(EAST), None);
    }
}

#[test]
fn a_breached_host_cancels_the_project_and_releases_the_site() {
    let mut w = laboratory();
    let initial = w.factions[&HOME].resources;
    let site = build(&mut w, HOME, CLOCK);
    let host = w.wonder_project(HOME).unwrap().host;
    w.breach_city(host);
    let report = w.step(&[]);
    assert_eq!(w.wonder_project(HOME), None);
    assert!(
        report
            .events
            .contains(&(HOME, Event::Wonder(CLOCK, WonderEvent::CityLost)))
    );
    assert_eq!(w.factions[&HOME].resources, initial);
    assert!(!w.construction_tiles().any(|t| t == site));
}

#[test]
fn sponsorship_drives_forecasts_and_real_ledger_output_once_per_secure_city() {
    let mut w = laboratory();
    let tower1 = tower(&mut w, HOME);
    let tower2 = tower(&mut w, HOME);
    build(&mut w, HOME, CLOCK);
    let host = w.wonder_project(HOME).unwrap().host;
    let city = w.spawn_building(HOME, BuildingKind::City, (16, 12));
    w.spawn_building(HOME, BuildingKind::Watchtower, (16, 14));
    let forecast = w.wonder_forecast(HOME, CLOCK).unwrap();
    assert_eq!(
        (forecast.sponsors, forecast.seconds, forecast.income),
        (2, 60, 36)
    );
    advance(&mut w, 60);
    let monument = w
        .buildings
        .values()
        .find(|b| b.wonder == Some(CLOCK))
        .unwrap();
    let id = monument.id;
    assert_eq!(monument.district_center(), Some(host));
    let earnings = |w: &World| {
        w.income_sources(HOME, ResourceKind::Knowledge)
            .find(|s| s.id == id)
            .map(|s| s.rate)
    };
    assert_eq!(earnings(&w), Some(SupplyRate::Regular(36)));
    let mut control = w.clone();
    control.buildings.remove(&id);
    advance(&mut w, 30);
    advance(&mut control, 30);
    assert_eq!(
        w.factions[&HOME].resources.knowledge - control.factions[&HOME].resources.knowledge,
        36
    );
    w.breach_city(city);
    assert_eq!(earnings(&w), Some(SupplyRate::Regular(18)));
    w.buildings.get_mut(&tower1).unwrap().hp = 0;
    assert_eq!(earnings(&w), Some(SupplyRate::Regular(18)));
    w.buildings.get_mut(&tower2).unwrap().owner = EAST;
    assert_eq!(earnings(&w), None);
}

#[test]
fn every_new_wonder_has_a_cost_age_and_district_gate() {
    for kind in WonderKind::ALL
        .into_iter()
        .filter(|w| w.spec().patronage.is_some())
    {
        let mut w = laboratory();
        let site = nearby_site(&w, HOME, BuildingKind::Wonder);
        let f = w.factions.get_mut(&HOME).unwrap();
        f.age = Age::Ancient;
        assert_eq!(w.check_wonder(HOME, kind, site), Err(WonderBlock::Age));
        let f = w.factions.get_mut(&HOME).unwrap();
        f.age = kind.spec().min_age;
        f.resources = Resources::default();
        assert_eq!(
            w.check_wonder(HOME, kind, site),
            Err(WonderBlock::Resources)
        );
        w.factions.get_mut(&HOME).unwrap().resources = kind.spec().cost;
        assert!(matches!(
            w.check_wonder(HOME, kind, (26, 26)),
            Err(WonderBlock::Site(_))
        ));
        build(&mut w, HOME, kind);
        assert_eq!(w.factions[&HOME].resources, Resources::default());
        assert_eq!(w.wonder_project(HOME).unwrap().kind, kind);
    }
}

#[test]
fn a_standard_wonder_countdown_needs_a_finished_project_and_ends_if_the_project_falls() {
    use crate::sim::Victory;
    let mut w = laboratory();
    for kind in [
        WonderKind::Pyramids,
        WonderKind::Colosseum,
        WonderKind::Colossus,
    ] {
        build(&mut w, HOME, kind);
    }
    assert_eq!(w.wonder_points(HOME), crate::WONDER_VICTORY_POINTS);
    w.step(&[]);
    let countdown = |w: &World| {
        w.victory_bids()
            .any(|(owner, bid)| owner == HOME && bid.kind == Victory::Wonders)
    };
    assert!(!countdown(&w));
    build(&mut w, HOME, CLOCK);
    advance(&mut w, 83);
    assert!(!countdown(&w));
    advance(&mut w, 1);
    assert!(countdown(&w));
    w.buildings
        .values_mut()
        .find(|b| b.wonder == Some(CLOCK))
        .unwrap()
        .hp = 0;
    w.step(&[]);
    assert!(!countdown(&w));
}
