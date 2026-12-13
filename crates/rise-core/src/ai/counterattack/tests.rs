use super::*;
use crate::ai::decide_commands;
use crate::{BuildingKind, FactionId, Tick, UnitKind};

const ATTACKER: FactionId = FactionId(0);
const DEFENDER: FactionId = FactionId(1);
const GUARD: EntityId = EntityId(10_000);
const REINFORCEMENT: EntityId = EntityId(10_001);

fn occupied_capital() -> (World, EntityId) {
    let mut world = World::new_skirmish(7, &["Rome", "Egypt"]);
    let city = world
        .buildings
        .values_mut()
        .find(|b| b.owner == DEFENDER && b.kind == BuildingKind::City)
        .unwrap();
    city.hp = 1;
    let (capital, center) = (city.id, city.center());
    world.units.clear();
    world
        .units
        .insert(GUARD, infantry(GUARD, ATTACKER, center, Order::Idle));
    world.step(&[(
        ATTACKER,
        Command::Attack {
            units: vec![GUARD],
            target: capital,
        },
    )]);
    assert!(matches!(
        world.city_status(capital),
        Some(CityStatus::Occupied {
            occupier: ATTACKER,
            ..
        })
    ));
    (world, capital)
}

fn infantry(id: EntityId, owner: FactionId, pos: Vec2, order: Order) -> Unit {
    Unit {
        id,
        owner,
        pos,
        order,
        kind: UnitKind::Hoplite,
        hp: UnitKind::Hoplite.spec().max_hp,
        cooldown: 0,
        service: crate::sim::Service::default(),
    }
}

fn add_reinforcement(world: &mut World, capital: EntityId, id: EntityId, order: Order) {
    let center = world.buildings[&capital].center();
    let pos = Vec2::new(center.x - 6 * crate::FIXED_SCALE, center.y);
    world.units.insert(id, infantry(id, DEFENDER, pos, order));
    world.recompute_vision();
}

fn retake_before_deadline(world: &mut World) {
    let siege = world.capital_sieges().next().unwrap();
    for _ in 0..siege.remaining_ticks {
        let commands: Vec<_> = decide_commands(world, DEFENDER)
            .into_iter()
            .map(|cmd| (DEFENDER, cmd))
            .collect();
        world.step(&commands);
        if world.city_status(siege.city) == Some(CityStatus::Secure)
            && world.buildings[&siege.city].owner == DEFENDER
        {
            assert!(!world.factions[&DEFENDER].defeated);
            assert!(world.capital_sieges().next().is_none());
            return;
        }
    }
    assert_eq!(
        world.buildings[&siege.city].owner, DEFENDER,
        "capital was not recovered before the deadline"
    );
    assert_eq!(world.city_status(siege.city), Some(CityStatus::Secure));
}

#[test]
fn occupied_capital_recalls_busy_infantry_and_focuses_guard() {
    let (mut world, capital) = occupied_capital();
    world.tick = Tick(40);
    let away = Order::MoveTo(Vec2::from_tile(8, 8));
    let second = EntityId(REINFORCEMENT.0 + 1);
    add_reinforcement(&mut world, capital, REINFORCEMENT, away);
    add_reinforcement(&mut world, capital, second, away);
    assert!(
        decide_commands(&world, DEFENDER).contains(&Command::Attack {
            units: vec![REINFORCEMENT, second],
            target: GUARD
        })
    );
    retake_before_deadline(&mut world);
}

#[test]
fn abandoned_occupation_is_reclaimed_without_attacking_the_city() {
    let (mut world, capital) = occupied_capital();
    world.units.remove(&GUARD);
    world.tick = Tick(40);
    add_reinforcement(&mut world, capital, REINFORCEMENT, Order::Idle);
    let center = world.buildings[&capital].center();
    assert!(
        decide_commands(&world, DEFENDER).contains(&Command::AttackMove {
            units: vec![REINFORCEMENT],
            target: center,
        })
    );
    retake_before_deadline(&mut world);
}

#[test]
fn assimilated_capital_is_breached_and_recaptured_before_defeat() {
    let (mut world, capital) = occupied_capital();
    let Some(CityStatus::Occupied {
        remaining_ticks, ..
    }) = world.city_status(capital)
    else {
        unreachable!("fixture must begin in occupation");
    };
    for _ in 0..remaining_ticks {
        world.step(&[]);
    }
    assert_eq!(world.buildings[&capital].owner, ATTACKER);
    assert_eq!(world.city_status(capital), Some(CityStatus::Secure));
    world.units.remove(&GUARD);
    world.tick = Tick(world.tick.0.div_ceil(40) * 40);
    for i in 0..3 {
        add_reinforcement(
            &mut world,
            capital,
            EntityId(REINFORCEMENT.0 + i),
            Order::Idle,
        );
    }
    assert!(
        decide_commands(&world, DEFENDER)
            .iter()
            .any(|cmd| matches!(cmd, Command::Attack { target, .. } if *target == capital))
    );
    retake_before_deadline(&mut world);
}

#[test]
fn armyless_defender_uses_its_barracks_for_reinforcements() {
    let (mut world, _) = occupied_capital();
    let barracks = world
        .buildings
        .values_mut()
        .find(|b| b.owner == DEFENDER && b.kind == BuildingKind::Library)
        .unwrap();
    barracks.kind = BuildingKind::Barracks;
    let barracks = barracks.id;
    world.tick = Tick(40);
    let orders = decide_commands(&world, DEFENDER);
    assert_eq!(
        orders,
        [Command::Train {
            building: barracks,
            kind: UnitKind::Hoplite
        }]
    );
    world.step(
        &orders
            .into_iter()
            .map(|cmd| (DEFENDER, cmd))
            .collect::<Vec<_>>(),
    );
    assert_eq!(
        world.buildings[&barracks].queue.front().map(|job| job.kind),
        Some(UnitKind::Hoplite)
    );
}
