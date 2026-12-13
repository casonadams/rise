use crate::{BuildingKind, Command, FactionId, UnitKind, Vec2, World};

const HOME: FactionId = FactionId(0);
const RIVAL: FactionId = FactionId(1);

#[test]
fn only_owned_producers_can_fly_a_rally_flag() {
    let mut world = World::new_skirmish(37, &["Home", "Rival"]);
    let target = Vec2::from_tile(12, 14);
    for kind in BuildingKind::ALL {
        let building = world.spawn_building(HOME, kind, (10, 15));
        let command = Command::SetRally { building, target };
        world.apply_command(RIVAL, &command);
        assert_eq!(world.buildings[&building].rally_point, None);
        world.apply_command(HOME, &command);
        let trains = UnitKind::ALL.into_iter().any(|unit| kind.can_train(unit));
        assert_eq!(
            world.buildings[&building].rally_point.is_some(),
            trains,
            "{kind:?}"
        );
    }
}

use crate::{EntityId, ManagementOrder, Order, ProductionOrder, TICKS_PER_SECOND, sim::RallyJob};

fn train(building: EntityId) -> Command {
    Command::Train {
        building,
        kind: UnitKind::Citizen,
    }
}

fn configure(building: EntityId, order: ProductionOrder) -> Command {
    Command::Manage(ManagementOrder::Production { building, order })
}

fn finish(world: &mut World, city: EntityId) -> EntityId {
    let ticks = world.buildings[&city].queue[0].ticks_left;
    let mut trained = None;
    for _ in 0..ticks {
        let report = world.step(&[]);
        for (owner, event) in report.events {
            if let crate::sim::Event::Trained(id) = event
                && owner == HOME
            {
                trained = Some(id);
            }
        }
    }
    trained.unwrap()
}

#[test]
fn a_city_fills_rally_workplaces_without_overbooking_and_sends_the_next_worker_to_gather() {
    let mut world = World::new_skirmish(91, &["Home", "Away"]);
    let city = world.capitals[&HOME];
    let kind = BuildingKind::Farm;
    let site = world.spawn_building(HOME, kind, (10, 14));
    let target = world.buildings[&site].center();
    world.apply_command(
        HOME,
        &Command::SetRally {
            building: city,
            target,
        },
    );
    assert_eq!(world.rally_job(city), Some(RallyJob::Work(site, kind)));
    for _ in 0..3 {
        world.apply_command(HOME, &train(city));
    }
    let first = finish(&mut world, city);
    assert_eq!(world.units[&first].order, Order::Work(site));
    assert_eq!(world.rally_job(city), None);
    let second = finish(&mut world, city);
    assert!(matches!(world.units[&second].order, Order::MoveTo(_)));
    assert_eq!(world.worker_slots(site).unwrap().assigned, 1);
    let node = world.known_deposits(HOME).next().unwrap();
    world.apply_command(
        HOME,
        &Command::SetRally {
            building: city,
            target: node.pos,
        },
    );
    assert_eq!(
        world.rally_job(city),
        Some(RallyJob::Gather(node.id, node.kind))
    );
    let third = finish(&mut world, city);
    assert_eq!(world.units[&third].order, Order::Gather(node.id));
    world.apply_command(HOME, &configure(city, ProductionOrder::ClearRally));
    assert_eq!(world.buildings[&city].rally_point, None);
}

#[test]
fn repeat_is_owned_requires_a_queued_unit_and_waits_for_payment() {
    let mut world = World::new_skirmish(37, &["Home", "Rival"]);
    let city = world.capitals[&HOME];
    let repeat = configure(city, ProductionOrder::Repeat(UnitKind::Citizen));
    world.apply_command(HOME, &repeat);
    assert_eq!(world.buildings[&city].repeating(), None);
    world.apply_command(HOME, &train(city));
    world.apply_command(RIVAL, &repeat);
    world.apply_command(
        HOME,
        &configure(city, ProductionOrder::Repeat(UnitKind::Scout)),
    );
    assert_eq!(world.buildings[&city].repeating(), None);
    world.apply_command(HOME, &repeat);
    let price = world.buildings[&city].queue[0].price;
    world.factions.get_mut(&HOME).unwrap().resources.food = 0;
    finish(&mut world, city);
    assert!(world.buildings[&city].queue.is_empty());
    assert_eq!(world.buildings[&city].repeating(), Some(UnitKind::Citizen));
    let mut control = world.clone();
    let stop = configure(city, ProductionOrder::FinishQueue);
    control.apply_command(HOME, &stop);
    world.apply_command(RIVAL, &stop);
    for game in [&mut world, &mut control] {
        game.factions.get_mut(&HOME).unwrap().resources.food = price.food;
        for _ in 0..TICKS_PER_SECOND {
            game.step(&[]);
        }
    }
    assert_eq!(world.buildings[&city].queue.len(), 1);
    assert!(control.buildings[&city].queue.is_empty());
    let food = control.factions[&HOME].resources.food;
    assert_eq!(world.factions[&HOME].resources.food, food - price.food);
    world.apply_command(
        HOME,
        &Command::Manage(ManagementOrder::CancelTraining(city)),
    );
    assert_eq!(world.buildings[&city].repeating(), None);
    assert_eq!(world.factions[&HOME].resources.food, food);
}

#[test]
fn full_population_suspends_recruitment_and_a_breach_ends_standing_orders() {
    let mut world = World::new_skirmish(37, &["Home", "Rival"]);
    let city = world.capitals[&HOME];
    world.apply_command(HOME, &train(city));
    world.apply_command(
        HOME,
        &configure(city, ProductionOrder::Repeat(UnitKind::Citizen)),
    );
    world.apply_command(
        HOME,
        &Command::SetRally {
            building: city,
            target: Vec2::from_tile(7, 12),
        },
    );
    for _ in world.population_used(HOME)..world.population_cap(HOME) {
        world.spawn_unit(HOME, UnitKind::Citizen, Vec2::from_tile(9, 7));
    }
    finish(&mut world, city);
    for _ in 0..TICKS_PER_SECOND {
        world.step(&[]);
    }
    assert!(world.buildings[&city].queue.is_empty());
    assert!(world.buildings[&city].repeating().is_some());
    let intruder = world.spawn_unit(RIVAL, UnitKind::Hoplite, world.buildings[&city].center());
    world.buildings.get_mut(&city).unwrap().hp = 1;
    world.recompute_vision();
    world.step(&[(
        RIVAL,
        Command::Attack {
            units: vec![intruder],
            target: city,
        },
    )]);
    assert!(world.producer(HOME, city).is_none());
    let capital = &world.buildings[&city];
    assert!(capital.repeating().is_none() && capital.rally_point.is_none());
}

#[test]
fn recruits_from_the_same_gate_can_share_a_deposit_without_stacking() {
    let mut world = World::new_skirmish(42, &["Home", "Rival"]);
    let city = world.capitals[&HOME];
    let node = world
        .known_deposits(HOME)
        .find(|n| n.kind == crate::ResourceKind::Timber)
        .unwrap();
    world.apply_command(
        HOME,
        &Command::SetRally {
            building: city,
            target: node.pos,
        },
    );
    for _ in 0..4 {
        world.apply_command(HOME, &train(city));
    }
    let recruits: Vec<_> = (0..4).map(|_| finish(&mut world, city)).collect();
    for _ in 0..10 * TICKS_PER_SECOND {
        world.step(&[]);
    }
    for (index, id) in recruits.iter().enumerate() {
        let unit = &world.units[id];
        assert_eq!(unit.order, Order::Gather(node.id));
        assert!(unit.pos.distance(node.pos) <= crate::sim::GATHER_RANGE);
        assert!(world.waypoints(*id).next().is_none());
        for other in &recruits[..index] {
            assert!(unit.pos.distance(world.units[other].pos) >= crate::FIXED_SCALE / 2);
        }
    }
    assert!(world.nodes[&node.id].remaining < node.remaining.unwrap());
}

#[test]
fn a_worker_just_beyond_the_job_radius_keeps_approaching() {
    let mut world = World::new_skirmish(9, &["Here", "There"]);
    let farm = world.spawn_building(HOME, BuildingKind::Farm, (7, 12));
    let pos = world.buildings[&farm].center();
    let unit = world.spawn_unit(
        HOME,
        UnitKind::Citizen,
        Vec2::new(pos.x + crate::FIXED_SCALE, pos.y + 1),
    );
    world.step(&[(
        HOME,
        Command::Work {
            units: vec![unit],
            building: farm,
        },
    )]);
    assert!(world.units[&unit].pos.distance_sq(pos) <= i64::from(crate::FIXED_SCALE).pow(2));
}
