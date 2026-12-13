use super::*;
use crate::{
    Command, FactionId, Maneuver, Nation, UnitKind, Vec2,
    sim::{Landscape, Opening, Skirmish},
};

const HOME: FactionId = FactionId(0);
const RIVAL: FactionId = FactionId(1);

fn arena() -> World {
    let mut world = World::new_skirmish(177, &["Home", "West"]);
    world.units.clear();
    world
}

fn run(world: &mut World, seconds: u32) {
    for _ in 0..seconds * TICKS_PER_SECOND {
        world.step(&[]);
    }
}

fn withdraw(ids: Vec<EntityId>) -> (FactionId, Command) {
    (HOME, Command::assign(ids, Maneuver::Recover))
}

#[test]
fn only_damage_dealt_to_fighting_units_earns_experience() {
    for (attacker, enemy, credit) in [
        (UnitKind::Slinger, UnitKind::Hoplite, 3),
        (UnitKind::Slinger, UnitKind::Citizen, 0),
        (UnitKind::Citizen, UnitKind::Slinger, 0),
        (UnitKind::Hoplite, UnitKind::Scout, 0),
    ] {
        let mut world = arena();
        let id = world.spawn_unit(HOME, attacker, Vec2::from_tile(11, 11));
        let target = world.spawn_unit(RIVAL, enemy, Vec2::from_tile(12, 11));
        world.units.get_mut(&target).unwrap().hp = 3;
        world.recompute_vision();
        let report = world.step(&[(
            HOME,
            Command::Attack {
                units: vec![id],
                target,
            },
        )]);
        assert_eq!(report.strikes[0].damage, 3);
        assert_eq!(world.units[&id].service.experience(), credit);
    }
}

#[test]
fn veterans_earn_a_bonus_that_survives_an_age_change_and_resync() {
    let mut world = arena();
    let id = world.spawn_unit(HOME, UnitKind::Slinger, Vec2::from_tile(11, 11));
    let target = world.spawn_unit(RIVAL, UnitKind::Hoplite, Vec2::from_tile(14, 11));
    world.recompute_vision();
    let first = world.step(&[
        (
            HOME,
            Command::Attack {
                units: vec![id],
                target,
            },
        ),
        (RIVAL, Command::assign(vec![target], Maneuver::Hold)),
    ]);
    let opening = first.strikes[0].damage;
    let mut last = opening;
    for _ in 0..15 * TICKS_PER_SECOND {
        let report = world.step(&[]);
        if let Some(strike) = report
            .strikes
            .first()
            .filter(|s| s.impact == super::super::Impact::Hit)
        {
            last = strike.damage;
        }
    }
    let record = world.units[&id].service;
    assert_eq!(record.experience(), 110);
    assert_eq!(record.rank(), Rank::Seasoned);
    assert!(last > opening, "expected a bonus on top of {opening}");
    world.factions.get_mut(&HOME).unwrap().age = crate::Age::Industrial;
    world.upgrade_force(HOME, crate::Age::Ancient, crate::Age::Industrial);
    let saved = postcard::to_allocvec(&world).unwrap();
    let resumed: World = postcard::from_bytes(&saved).unwrap();
    assert_eq!(resumed.units[&id].service, record);
    assert_eq!(resumed.checksum(), world.checksum());
}

#[test]
fn retreat_only_redirects_the_wounded_and_reroutes_when_the_fort_falls() {
    let mut world = arena();
    let fort = world.spawn_building(HOME, BuildingKind::Fort, (19, 18));
    let pos = Vec2::from_tile(20, 18);
    let hurt = world.spawn_unit(HOME, UnitKind::Cavalry, pos);
    let well = world.spawn_unit(HOME, UnitKind::Hoplite, pos);
    let rival = world.spawn_unit(RIVAL, UnitKind::Slinger, Vec2::from_tile(49, 49));
    world.units.get_mut(&hurt).unwrap().hp = 12;
    world.units.get_mut(&rival).unwrap().hp = 18;
    world.step(&[
        (HOME, Command::assign(vec![well], Maneuver::Hold)),
        withdraw(vec![hurt, well, rival]),
    ]);
    assert_eq!(
        world.units[&hurt].order,
        Order::Duty(Duty::Recovering(fort))
    );
    assert_eq!(world.units[&well].order, Order::Duty(Duty::Holding));
    assert_ne!(
        world.units[&rival].order,
        Order::Duty(Duty::Recovering(fort))
    );
    run(&mut world, 1);
    assert_eq!(world.units[&hurt].hp, 12 + RECOVERY_PER_SECOND);
    world.buildings.get_mut(&fort).unwrap().hp = 0;
    world.step(&[]);
    let city = world.capitals[&HOME];
    assert_eq!(
        world.units[&hurt].order,
        Order::Duty(Duty::Recovering(city))
    );
    assert_eq!(world.buildings[&city].kind, BuildingKind::City);
    run(&mut world, 45);
    let unit = &world.units[&hurt];
    assert!(
        unit.pos
            .within(world.buildings[&city].center(), RECOVERY_RADIUS)
    );
    assert_eq!(unit.hp, world.unit_spec(unit).max_hp);
    assert_eq!(unit.order, Order::Idle);
}

#[test]
fn incoming_attacks_delay_recovery_even_at_home() {
    let mut world = arena();
    let pos = world.buildings[&world.capitals[&HOME]].center();
    let id = world.spawn_unit(HOME, UnitKind::Hoplite, pos);
    world.units.get_mut(&id).unwrap().hp = 90;
    let enemy = world.spawn_unit(RIVAL, UnitKind::Slinger, pos);
    world.recompute_vision();
    world.step(&[
        withdraw(vec![id]),
        (
            RIVAL,
            Command::Attack {
                units: vec![enemy],
                target: id,
            },
        ),
    ]);
    let hp = world.units[&id].hp;
    assert!(hp < 90);
    world.units.remove(&enemy);
    run(&mut world, RECOVERY_DELAY - 1);
    assert_eq!(world.units[&id].hp, hp);
    run(&mut world, 2);
    assert_eq!(world.units[&id].hp, hp + RECOVERY_PER_SECOND);
}

#[test]
fn only_a_harbor_can_restore_a_ship_and_it_never_runs_aground() {
    let mut world = World::new_game(
        8,
        &[("Home", Nation::China), ("Rival", Nation::Rome)],
        Skirmish::new(Landscape::Archipelago, Opening::Classical),
    );
    let tile = world.coastal_sites(HOME).next().unwrap();
    let (x, y) = world.map.landing(tile).unwrap();
    let id = world.spawn_unit(HOME, UnitKind::Warship, Vec2::from_tile(x, y));
    world.units.get_mut(&id).unwrap().hp = 43;
    world.step(&[withdraw(vec![id])]);
    assert_eq!(world.units[&id].order, Order::Idle);
    let port = world.spawn_building(HOME, BuildingKind::Harbor, tile);
    world.step(&[withdraw(vec![id])]);
    assert_eq!(world.units[&id].order, Order::Duty(Duty::Recovering(port)));
    for _ in 0..50 * TICKS_PER_SECOND {
        world.step(&[]);
        let (x, y) = world.units[&id].pos.to_tile();
        assert!(world.map.navigable(x, y));
    }
    assert_eq!(
        world.units[&id].hp,
        world.unit_spec(&world.units[&id]).max_hp
    );
}

#[test]
fn an_incoming_hit_interrupts_healing_on_the_same_tick_regardless_of_unit_order() {
    let mut world = arena();
    let pos = world.buildings[&world.capitals[&HOME]].center();
    let id = world.spawn_unit(HOME, UnitKind::Hoplite, pos);
    world.units.get_mut(&id).unwrap().hp = 90;
    let enemy = world.spawn_unit(RIVAL, UnitKind::Slinger, pos);
    world.tick = Tick(u64::from(TICKS_PER_SECOND - 1));
    world.recompute_vision();
    let report = world.step(&[
        withdraw(vec![id]),
        (
            RIVAL,
            Command::Attack {
                units: vec![enemy],
                target: id,
            },
        ),
    ]);
    let damage = report
        .strikes
        .iter()
        .find(|s| s.target.id == id)
        .unwrap()
        .damage;
    assert_eq!(world.units[&id].hp, 90 - damage);
}
