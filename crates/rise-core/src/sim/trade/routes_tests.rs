use super::*;
use crate::{
    Nation, TICKS_PER_SECOND, Terrain, Vec2,
    sim::{Landscape, Opening, Skirmish},
};

const HOME: FactionId = FactionId(0);
const AWAY: FactionId = FactionId(1);

fn venture() -> (World, RouteOrder, EntityId) {
    let mut world = World::new_skirmish(17, &["West", "East"]);
    let home = world.cities(HOME).next().unwrap().id;
    let origin = world.spawn_building(HOME, BuildingKind::City, (14, 8));
    let destination = world.spawn_building(HOME, BuildingKind::City, (14, 15));
    let carrier = world.spawn_unit(HOME, UnitKind::Caravan, world.buildings[&origin].center());
    (
        world,
        RouteOrder {
            carrier,
            origin,
            destination,
        },
        home,
    )
}

#[test]
fn a_directed_caravan_earns_the_previewed_wealth_and_arrival_bonuses_only_once() {
    let (mut world, plan, home) = venture();
    let info = world.route_offer(HOME, plan).unwrap();
    assert_eq!(info.road, RoadLink::Planned);
    let initial = world.factions[&HOME].resources.wealth;
    let mut report = world.step(&[(HOME, plan.command())]);
    assert_eq!(
        world.trade_output(&world.units[&plan.carrier]),
        Some(info.wealth)
    );
    assert!(report.events.is_empty());
    for _ in 1..25 * TICKS_PER_SECOND {
        report = world.step(&[]);
        assert!(report.events.is_empty());
    }
    let in_progress = world.units[&plan.carrier].order;
    assert!(matches!(in_progress,Order::Trade(route) if route.leg.established()));
    let receipts = world.commerce_income(HOME)[ResourceKind::Wealth as usize].earned;
    assert_eq!(
        world.factions[&HOME].resources.wealth - initial,
        info.arrivals + receipts
    );
    assert!(info.arrivals > 0 && receipts > 0);
    let reverse = RouteOrder {
        origin: plan.destination,
        destination: plan.origin,
        ..plan
    };
    assert_eq!(world.route_offer(HOME, reverse), Err(RouteBlock::Current));
    world.apply_command(HOME, &reverse.command());
    assert_eq!(world.units[&plan.carrier].order, in_progress);
    let next = RouteOrder {
        origin: home,
        ..plan
    };
    world.apply_command(HOME, &next.command());
    assert_previous_route(&world, plan, reverse);
    assert_eq!(world.route_offer(HOME, next), Err(RouteBlock::Current));
}

fn assert_previous_route(world: &World, plan: RouteOrder, reverse: RouteOrder) {
    for route in [plan, reverse] {
        let offer = world.route_offer(HOME, route).unwrap();
        assert_eq!(offer.arrivals, 0);
        assert_eq!(offer.road, RoadLink::Open);
        assert_eq!(
            world.road_link(AWAY, route.origin, route.destination),
            RoadLink::Unavailable
        );
    }
}

#[test]
fn competing_orders_reserve_both_directions_in_the_same_tick() {
    let (mut world, plan, home) = venture();
    let other = world.spawn_unit(HOME, UnitKind::Caravan, world.buildings[&home].center());
    let second = RouteOrder {
        carrier: other,
        origin: plan.destination,
        destination: plan.origin,
    };
    world.step(&[(HOME, plan.command()), (HOME, second.command())]);
    assert_eq!(world.route_offer(HOME, plan), Err(RouteBlock::Current));
    assert_eq!(world.route_offer(HOME, second), Err(RouteBlock::Taken));
    assert!(!matches!(world.units[&other].order,Order::Trade(route)
        if (route.origin,route.destination)==(second.origin,second.destination)));
    assert!(
        world
            .route_offer(
                HOME,
                RouteOrder {
                    origin: home,
                    ..second
                }
            )
            .is_ok()
    );
}

#[test]
fn a_stale_or_forged_trade_order_cannot_disturb_a_working_line() {
    let (mut world, plan, home) = venture();
    let away = world.cities(AWAY).next().unwrap().id;
    let worker = world
        .units
        .values()
        .find(|u| u.owner == HOME && u.kind == UnitKind::Citizen)
        .unwrap()
        .id;
    world.apply_command(HOME, &plan.command());
    world.buildings.get_mut(&home).unwrap().hp = 0;
    for (actor, order, block) in [
        (AWAY, plan, RouteBlock::Carrier),
        (
            HOME,
            RouteOrder {
                carrier: worker,
                ..plan
            },
            RouteBlock::Carrier,
        ),
        (
            HOME,
            RouteOrder {
                origin: home,
                ..plan
            },
            RouteBlock::Unavailable,
        ),
        (
            HOME,
            RouteOrder {
                destination: away,
                ..plan
            },
            RouteBlock::Unavailable,
        ),
        (
            HOME,
            RouteOrder {
                destination: plan.origin,
                ..plan
            },
            RouteBlock::Same,
        ),
    ] {
        assert_eq!(world.route_offer(actor, order), Err(block));
        let before = world.clone();
        world.apply_command(actor, &order.command());
        assert_eq!(world, before);
    }
}

#[test]
fn shipping_links_harbors_and_rejects_inland_stops() {
    let mut world = World::new_game(
        501,
        &[("West", Nation::Rome), ("East", Nation::Greece)],
        Skirmish::new(Landscape::Archipelago, Opening::Industrial),
    );
    let tile = world.coastal_sites(HOME).next().unwrap();
    let origin = world.spawn_building(HOME, BuildingKind::Harbor, tile);
    let other = world.coastal_sites(HOME).next().unwrap();
    let destination = world.spawn_building(HOME, BuildingKind::Harbor, other);
    let (x, y) = world.map.landing(tile).unwrap();
    let carrier = world.spawn_unit(HOME, UnitKind::TradeShip, Vec2::from_tile(x, y));
    let plan = RouteOrder {
        carrier,
        origin,
        destination,
    };
    let city = world.cities(HOME).next().unwrap().id;
    assert_eq!(
        world.route_offer(
            HOME,
            RouteOrder {
                origin: city,
                ..plan
            }
        ),
        Err(RouteBlock::Unavailable)
    );
    let info = world.route_offer(HOME, plan).unwrap();
    assert_eq!(info.road, RoadLink::Unavailable);
    world.apply_command(HOME, &plan.command());
    assert_eq!(
        world.trade_destination(&world.units[&carrier]),
        Some(Vec2::from_tile(x, y))
    );
    world.step(&[]);
    let (tx, ty) = world.map.landing(other).unwrap();
    assert_eq!(
        world.trade_destination(&world.units[&carrier]),
        Some(Vec2::from_tile(tx, ty))
    );
    for _ in 0..60 * TICKS_PER_SECOND {
        world.step(&[]);
    }
    assert_eq!(
        world.trade_output(&world.units[&carrier]),
        Some(info.wealth)
    );
    assert!(matches!(world.units[&carrier].order,Order::Trade(route) if route.leg.established()));
    assert_eq!(world.trade_roads(HOME).count(), 0);
}

fn finish_journey(world: &mut World, route: RouteOrder) {
    world.apply_command(HOME, &route.command());
    for _ in 0..120 * TICKS_PER_SECOND {
        if matches!(world.units[&route.carrier].order,Order::Trade(journey) if journey.leg.established())
        {
            return;
        }
        assert_eq!(world.trade_roads(HOME).count(), 0);
        world.step(&[]);
    }
    assert!(
        matches!(world.units[&route.carrier].order,Order::Trade(journey) if journey.leg.established())
    );
}

#[test]
fn a_round_trip_opens_one_road_and_only_friendly_control_increases_speed() {
    let (mut world, plan, home) = venture();
    world.recompute_borders();
    let middle = Vec2::from_tile(14, 11);
    let traveler = world.spawn_unit(HOME, UnitKind::Citizen, middle);
    let speed = world.effective_speed(&world.units[&traveler]);
    finish_journey(&mut world, plan);
    assert_eq!(world.trade_roads(HOME).count(), 1);
    assert_eq!(world.trade_roads(AWAY).count(), 0);
    let road = world.road_at(HOME, middle).unwrap();
    assert!(road.links(plan.destination, plan.origin));
    assert!(!road.links(home, plan.origin));
    let expected = speed * (100 + ROAD_SPEED_BONUS) / 100;
    assert_eq!(world.effective_speed(&world.units[&traveler]), expected);
    let radius = crate::FIXED_SCALE / 2;
    for (dx, boosted) in [
        (-radius - 1, false),
        (-radius, true),
        (radius, true),
        (radius + 1, false),
    ] {
        let pos = Vec2::new(middle.x + dx, middle.y);
        assert_eq!(world.road_at(HOME, pos).is_some(), boosted);
    }
    let index = world.map.index(14, 11).unwrap();
    world.map.contested[index] = true;
    assert_eq!(world.effective_speed(&world.units[&traveler]), speed);
    world.map.contested[index] = false;
    world.map.owners[index] = Some(AWAY);
    assert_eq!(world.effective_speed(&world.units[&traveler]), speed);
    assert!(world.road_at(AWAY, middle).is_none());
}

#[test]
fn roads_survive_rerouting_and_suspend_while_either_city_is_lost() {
    use crate::sim::CityStatus;
    let (mut world, plan, home) = venture();
    finish_journey(&mut world, plan);
    world.apply_command(
        HOME,
        &RouteOrder {
            origin: home,
            ..plan
        }
        .command(),
    );
    for city in [plan.origin, plan.destination] {
        for status in [
            CityStatus::Breached,
            CityStatus::Occupied {
                occupier: AWAY,
                remaining_ticks: 40,
            },
        ] {
            world.city_statuses.insert(city, status);
            assert_eq!(world.trade_roads(HOME).count(), 0);
            world.city_statuses.remove(&city);
            assert_eq!(world.trade_roads(HOME).count(), 1);
        }
        world.buildings.get_mut(&city).unwrap().owner = AWAY;
        assert_eq!(world.trade_roads(HOME).count(), 0);
        assert_eq!(world.trade_roads(AWAY).count(), 0);
        world.buildings.get_mut(&city).unwrap().owner = HOME;
        assert_eq!(world.trade_roads(HOME).count(), 1);
    }
}

#[test]
fn derived_roads_never_affect_a_save_or_the_checksum_and_rebuild_on_the_next_turn() {
    let (mut world, plan, _) = venture();
    finish_journey(&mut world, plan);
    let bytes = postcard::to_allocvec(&world).unwrap();
    let mut restored: World = postcard::from_bytes(&bytes).unwrap();
    let path = world
        .trade_roads(HOME)
        .next()
        .unwrap()
        .segments()
        .collect::<Vec<_>>();
    assert_eq!(world, restored);
    assert_eq!(bytes, postcard::to_allocvec(&world).unwrap());
    assert_eq!(world.checksum(), restored.checksum());
    for _ in 0..20 * TICKS_PER_SECOND {
        world.step(&[]);
        restored.step(&[]);
    }
    assert_eq!(
        restored
            .trade_roads(HOME)
            .next()
            .unwrap()
            .segments()
            .collect::<Vec<_>>(),
        path
    );
    assert_eq!(world.checksum(), restored.checksum());
}

fn cross_country(landscape: Landscape) -> (World, RouteOrder) {
    let mut world = World::new_game(
        501,
        &[("West", Nation::Rome), ("East", Nation::Greece)],
        Skirmish::new(landscape, Opening::Industrial),
    );
    let home = world.cities(HOME).next().unwrap();
    let origin = home.id;
    let start = home.center();
    let (x, y) = home.tile;
    let opposite = (world.map.width - 1 - x, y);
    let destination = world.spawn_building(HOME, BuildingKind::City, opposite);
    assert!(
        !world
            .map
            .overland_connection(start, world.buildings[&destination].center())
    );
    let carrier = world.spawn_unit(HOME, UnitKind::Caravan, start);
    world.recompute_borders();
    (
        world,
        RouteOrder {
            carrier,
            origin,
            destination,
        },
    )
}

#[test]
fn river_roads_follow_the_bridge_and_stay_off_open_water() {
    let (mut world, route) = cross_country(Landscape::Riverlands);
    assert_eq!(
        world.route_offer(HOME, route).unwrap().road,
        RoadLink::Planned
    );
    finish_journey(&mut world, route);
    let road = world.trade_roads(HOME).next().unwrap();
    assert!(road.segments().count() > 1);
    assert!(
        road.segments()
            .all(|(a, b)| world.map.overland_connection(a, b))
    );
    assert!((0..world.map.height).any(|y| {
        let x = world.map.width / 2;
        world.map.terrain_at(x, y) == Terrain::Bridge && road.contains(Vec2::from_tile(x, y))
    }));
}

#[test]
fn a_caravan_that_sails_between_islands_still_earns_wealth_without_paving_the_sea() {
    let (mut world, route) = cross_country(Landscape::Archipelago);
    let quote = world.route_offer(HOME, route).unwrap();
    assert_eq!(quote.road, RoadLink::Unavailable);
    finish_journey(&mut world, route);
    assert_eq!(
        world.trade_output(&world.units[&route.carrier]),
        Some(quote.wealth)
    );
    assert_eq!(world.trade_roads(HOME).count(), 0);
}
