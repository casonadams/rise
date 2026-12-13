use super::*;
use crate::{
    Command, EntityId, Nation, Resources, TICKS_PER_SECOND, UnitKind,
    sim::{Landscape, Opening, Skirmish, TrainingBlock},
};

const HOME: FactionId = FactionId(0);

fn islands(seed: u64) -> World {
    let mut world = World::new_game(
        seed,
        &[("Home", Nation::China), ("Rival", Nation::Rome)],
        Skirmish::new(Landscape::Archipelago, Opening::Classical),
    );
    world.factions.get_mut(&HOME).unwrap().resources =
        Resources::new(3000, 3000, 3000, 3000, 3000, 3000);
    world
}

fn build_port(world: &mut World) -> EntityId {
    let tile = world.coastal_sites(HOME).next().expect("open coast");
    let worker = world.spawn_unit(HOME, UnitKind::Citizen, Vec2::from_tile(tile.0, tile.1));
    world.apply_command(
        HOME,
        &Command::Construct {
            builder: worker,
            kind: BuildingKind::Harbor,
            tile,
        },
    );
    for _ in 0..BuildingKind::Harbor.construction_ticks().unwrap() {
        world.step(&[]);
    }
    world
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Harbor && b.tile == tile)
        .unwrap()
        .id
}

fn assert_at_sea(world: &World, id: EntityId) {
    let u = &world.units[&id];
    let (x, y) = u.pos.to_tile();
    assert!(world.map.navigable(x, y), "{x} {y} {:?}", u.order);
    assert!(!world.embarked(u));
}

#[test]
fn coastal_placement_and_queued_construction_reserve_separated_waterfronts() {
    let mut world = islands(501);
    assert_eq!(
        world.check_site(HOME, BuildingKind::Harbor, (10, 14)),
        Err(PlacementBlock::MissingShore)
    );
    let sites = world.coastal_sites(HOME).collect::<Vec<_>>();
    let tile = sites[0];
    let worker = world.spawn_unit(HOME, UnitKind::Citizen, Vec2::from_tile(10, 10));
    world.apply_command(
        HOME,
        &Command::Construct {
            builder: worker,
            kind: BuildingKind::Harbor,
            tile,
        },
    );
    assert!(sites.into_iter().any(|t| matches!(
        world.check_site(HOME, BuildingKind::Harbor, t),
        Err(PlacementBlock::NearbyHarbor { .. })
    )));
    assert!(world.coastal_sites(HOME).next().is_some());
}

#[test]
fn fishing_boats_find_independent_grounds_and_respect_the_food_cap() {
    let mut world = islands(8);
    let port = build_port(&mut world);
    assert!(world.discovered_shoals(HOME).count() >= 2);
    for _ in 0..2 {
        world.apply_command(
            HOME,
            &Command::Train {
                building: port,
                kind: UnitKind::FishingBoat,
            },
        );
    }
    let mut baseline = world.clone();
    baseline.buildings.get_mut(&port).unwrap().queue.clear();
    for _ in 0..TICKS_PER_SECOND * 90 {
        world.step(&[]);
        baseline.step(&[]);
    }
    let boats: Vec<_> = world
        .units
        .values()
        .filter(|u| u.kind == UnitKind::FishingBoat)
        .collect();
    assert_eq!(boats.len(), 2);
    assert_ne!(boats[0].order, boats[1].order);
    for boat in boats {
        assert_at_sea(&world, boat.id);
        assert_eq!(boat.order, Order::Fish(boat.pos));
    }
    let food = ResourceKind::Food as usize;
    let reading = world.commerce_income(HOME)[food];
    assert!(reading.earned > baseline.commerce_income(HOME)[food].earned);
    assert!(reading.capped && reading.earned <= reading.limit.unwrap());
}

#[test]
fn sea_trade_reserves_both_ports_and_stops_if_one_is_lost() {
    let mut world = islands(400);
    let first = build_port(&mut world);
    let offer = |w: &World| w.training_offer(HOME, first, UnitKind::TradeShip);
    assert_eq!(offer(&world), Err(TrainingBlock::TradeRoute));
    let second = build_port(&mut world);
    assert!(offer(&world).is_ok());
    world.apply_command(
        HOME,
        &Command::Train {
            building: first,
            kind: UnitKind::TradeShip,
        },
    );
    assert_eq!(offer(&world), Err(TrainingBlock::TradeRoute));
    let mut outbound = false;
    let mut inbound = false;
    for _ in 0..TICKS_PER_SECOND * 90 {
        world.step(&[]);
        for ship in world
            .units
            .values()
            .filter(|u| u.kind == UnitKind::TradeShip)
        {
            assert_at_sea(&world, ship.id);
            if let Order::Trade(route) = ship.order {
                outbound |= route.leg == crate::types::TradeLeg::Outbound;
                inbound |= route.leg == crate::types::TradeLeg::Inbound;
            }
        }
    }
    assert!(outbound && inbound);
    let income = world.commerce_income(HOME)[ResourceKind::Wealth as usize].earned;
    world.buildings.get_mut(&second).unwrap().hp = 0;
    for _ in 0..TICKS_PER_SECOND * 32 {
        world.step(&[]);
    }
    let ship = world
        .units
        .values()
        .find(|u| u.kind == UnitKind::TradeShip)
        .unwrap();
    assert_eq!(ship.order, Order::Idle);
    assert!(world.commerce_income(HOME)[ResourceKind::Wealth as usize].earned < income);
}

#[test]
fn the_harbor_preview_never_outlines_unexplored_coasts() {
    let world = World::new_game(
        8,
        &[("Home", Nation::China), ("Rival", Nation::Rome)],
        Skirmish::new(Landscape::Archipelago, Opening::Industrial),
    );
    let sites = world.coastal_sites(HOME).collect::<Vec<_>>();
    assert!(!sites.is_empty());
    assert!(
        sites
            .into_iter()
            .all(|(x, y)| world.visibility_at(HOME, x, y) != Visibility::Unexplored)
    );
}

#[test]
fn industrial_borders_stop_at_the_shore_until_a_new_island_is_settled() {
    let mut world = World::new_game(
        8,
        &[("Home", Nation::Persia), ("Rival", Nation::Rome)],
        Skirmish::new(Landscape::Archipelago, Opening::Industrial),
    );
    let mut left_home = false;
    let mut far_shore = None;
    for x in 10..world.map.width / 2 {
        if !world.map.is_passable(x, 10) {
            left_home = true;
        } else if left_home {
            assert_eq!(
                world.map.owner_at(x, 10),
                None,
                "leaked across water at {x}"
            );
            far_shore.get_or_insert((x, 10));
        }
    }
    let tile = far_shore.unwrap();
    world.spawn_unit(HOME, UnitKind::Scout, Vec2::from_tile(tile.0, tile.1));
    world.recompute_vision();
    assert_eq!(
        world.check_site(HOME, BuildingKind::Harbor, tile),
        Err(PlacementBlock::OutsideBorder)
    );
    world.spawn_building(HOME, BuildingKind::City, (world.map.width / 2, 10));
    world.recompute_borders();
    assert_eq!(world.map.owner_at(tile.0, tile.1), Some(HOME));
}
