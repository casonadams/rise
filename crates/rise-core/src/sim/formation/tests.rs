use super::*;
use crate::{FIXED_SCALE, UnitKind};
use std::collections::BTreeSet;

const HOME: FactionId = FactionId(0);
const EAST: Vec2 = Vec2::from_tile(32, 22);

fn field() -> (World, Vec<EntityId>) {
    let mut world = World::new_skirmish(29, &["A", "B"]);
    let squad = [
        UnitKind::Siege,
        UnitKind::Slinger,
        UnitKind::Hoplite,
        UnitKind::Cavalry,
        UnitKind::Slinger,
        UnitKind::Hoplite,
    ]
    .into_iter()
    .enumerate()
    .map(|(i, kind)| world.spawn_unit(HOME, kind, Vec2::from_tile(12, 15 + i as i32)))
    .collect();
    (world, squad)
}

fn plan(formation: Formation) -> March {
    March {
        formation,
        face: Some(EAST),
        ..March::new(Vec2::from_tile(23, 22), MarchMode::AttackMove)
    }
}

#[test]
fn front_ranks_face_the_ordered_direction_with_siege_behind_them() {
    let (mut world, ids) = field();
    for (shape, rows) in [
        (Formation::Line, 2),
        (Formation::Column, 6),
        (Formation::Wedge, 3),
        (Formation::Block, 2),
    ] {
        let order = plan(shape);
        let slots = world.march_plan(HOME, &ids, order);
        assert_eq!(slots.len(), ids.len());
        let ranks = slots
            .iter()
            .map(|s| s.destination.x)
            .collect::<BTreeSet<_>>();
        assert_eq!(ranks.len(), rows, "{shape:?}");
        let artillery = slots.iter().find(|s| s.unit == ids[0]).unwrap().destination;
        assert_eq!(artillery.x, *ranks.first().unwrap());
        world.apply_command(HOME, &order.command(ids.clone()));
        for s in slots {
            assert_eq!(
                world.units[&s.unit].order,
                Order::AttackMove {
                    destination: s.destination,
                    target: None
                }
            );
        }
    }
}

#[test]
fn every_shape_ignores_forgeries_duplicates_and_selection_order() {
    let (mut world, mut ids) = field();
    let foreign = world.spawn_unit(FactionId(1), UnitKind::Hoplite, EAST);
    let builder = world.spawn_unit(HOME, UnitKind::Citizen, EAST);
    let mut input = ids.clone();
    input.reverse();
    input.extend([ids[0], foreign, builder, EntityId(u32::MAX)]);
    ids.rotate_left(1);
    for shape in [
        Formation::Block,
        Formation::Line,
        Formation::Wedge,
        Formation::Column,
    ] {
        for target in [
            Vec2::ZERO,
            Vec2::new(i32::MAX, i32::MIN),
            Vec2::from_tile(24, 12),
        ] {
            let order = March {
                target,
                ..plan(shape)
            };
            let stations = world.march_plan(HOME, &input, order);
            assert_eq!(stations, world.march_plan(HOME, &ids, order));
            let tiles = stations
                .iter()
                .map(|p| p.destination.to_tile())
                .collect::<BTreeSet<_>>();
            assert_eq!(tiles.len(), ids.len());
            assert!(tiles.iter().all(|&(x, y)| world.map.is_passable(x, y)));
        }
    }
}

#[test]
fn an_oriented_column_keeps_even_fast_units_at_the_pace_of_the_slowest() {
    let (mut world, ids) = field();
    let speed = ids
        .iter()
        .map(|id| world.unit_spec(&world.units[id]).speed_per_tick)
        .min()
        .unwrap();
    let start: Vec<_> = ids.iter().map(|id| world.units[id].pos).collect();
    world.step(&[(HOME, plan(Formation::Column).command(ids.clone()))]);
    for (id, origin) in ids.iter().zip(start) {
        assert!((world.units[id].pos.distance(origin) - speed).abs() <= 2);
    }
    world.apply_command(
        HOME,
        &Command::Move {
            units: ids.clone(),
            target: EAST,
        },
    );
    let horse = &world.units[&ids[3]];
    assert!(world.effective_speed(horse) > speed);
}

fn append(target: Vec2, mode: MarchMode) -> March {
    March {
        queueing: Queueing::Append,
        ..March::new(target, mode)
    }
}

#[test]
fn queued_travel_reaches_each_stop_in_order_and_waits_when_paused() {
    let (mut world, ids) = field();
    let id = ids[3];
    let start = world.units[&id].pos;
    let route = [
        Vec2::from_tile(15, 20),
        Vec2::from_tile(17, 20),
        Vec2::from_tile(17, 23),
    ];
    for destination in route {
        world.apply_command(
            HOME,
            &append(destination, MarchMode::Move).command(vec![id]),
        );
    }
    assert_eq!(world.units[&id].pos, start);
    assert_eq!(world.queued_stops(id).collect::<Vec<_>>(), route[1..]);
    let mut reached = Vec::new();
    for _ in 0..400 {
        world.step(&[]);
        let unit = &world.units[&id];
        if route.contains(&unit.pos) {
            reached.push(unit.pos);
        }
        if unit.order == Order::Idle {
            break;
        }
    }
    assert_eq!(reached, route);
    assert_eq!(world.queued_stops(id).len(), 0);
    assert_eq!(world.units[&id].order, Order::Idle);
}

#[test]
fn orders_can_replace_or_stop_an_entire_bounded_route() {
    let (mut world, ids) = field();
    let march = append(EAST, MarchMode::AttackMove).command(ids.clone());
    for _ in 0..WAYPOINT_LIMIT + 5 {
        world.apply_command(HOME, &march);
    }
    for &id in &ids {
        assert_eq!(world.queued_stops(id).len(), WAYPOINT_LIMIT);
    }
    let stop = Command::Manage(ManagementOrder::Stop(ids[..3].to_vec()));
    world.apply_command(HOME, &stop);
    let replacement = March::new(Vec2::from_tile(11, 11), MarchMode::Move);
    world.apply_command(HOME, &replacement.command(ids[3..].to_vec()));
    for (index, id) in ids.iter().enumerate() {
        assert_eq!(world.queued_stops(*id).len(), 0);
        if index < 3 {
            assert_eq!(world.units[id].order, Order::Idle);
        } else {
            assert!(
                matches!(world.units[id].order,Order::MoveTo(goal) if goal.distance(replacement.target)<FIXED_SCALE)
            );
        }
    }
}
