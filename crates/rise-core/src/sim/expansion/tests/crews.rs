use super::*;
use crate::{
    ManagementOrder, Staffing,
    sim::{Event, Labor},
};

const HOME: FactionId = FactionId(0);
const AWAY: FactionId = FactionId(1);
const TILE: (i32, i32) = (11, 9);

fn market_world() -> World {
    let mut world = World::new_skirmish(7, &["Rome", "Shore"]);
    world.factions.get_mut(&HOME).unwrap().tech.commerce = 1;
    world
}

fn market(builder: EntityId) -> Command {
    Command::Construct {
        builder,
        kind: BuildingKind::Market,
        tile: TILE,
    }
}

fn assist(citizen: EntityId) -> Command {
    Command::assist(citizen, TILE)
}

fn job(world: &World) -> BuildingWork {
    world.building_work(HOME).next().unwrap()
}

#[test]
fn up_to_three_builders_speed_construction_without_extra_cost() {
    for (count, duration) in [
        (1, MARKET_BUILD_TICKS),
        (2, (2 * MARKET_BUILD_TICKS).div_ceil(3)),
        (3, MARKET_BUILD_TICKS / 2),
    ] {
        let mut world = market_world();
        let workers: Vec<_> = (0..count)
            .map(|_| worker_at(&mut world, HOME, TILE))
            .collect();
        let mut balance = world.factions[&HOME].resources;
        assert!(balance.spend(world.site_cost(HOME, BuildingKind::Market, TILE)));
        world.apply_command(HOME, &market(workers[0]));
        for &helper in &workers[1..] {
            world.apply_command(HOME, &assist(helper));
        }
        assert_eq!(world.factions[&HOME].resources, balance);
        assert_eq!(job(&world).ticks_left, duration);
        assert_eq!(job(&world).on_site, count);
        elapse(&mut world, duration - 1);
        assert_eq!(job(&world).ticks_left, 1);
        let report = world.step(&[]);
        assert!(
            report
                .events
                .iter()
                .any(|e| matches!(e, (HOME, Event::Constructed(_))))
        );
        assert_eq!(world.building_work(HOME).count(), 0);
        assert!(
            workers
                .iter()
                .all(|id| world.units[id].order == Order::Idle)
        );
    }
}

#[test]
fn assignments_choose_the_nearest_citizens_and_enforce_ownership_and_capacity() {
    let mut world = market_world();
    let leader = worker_at(&mut world, HOME, TILE);
    let one = worker_at(&mut world, HOME, (11, 10));
    let two = worker_at(&mut world, HOME, (12, 9));
    let far = worker_at(&mut world, HOME, (8, 9));
    let rival = worker_at(&mut world, AWAY, TILE);
    let scout = world.spawn_unit(HOME, UnitKind::Scout, Vec2::from_tile(11, 9));
    let selected = [far, two, scout, rival, two, leader, one];
    assert_eq!(
        world.builders_for(HOME, &selected, TILE),
        vec![leader, one, two]
    );
    world.apply_command(HOME, &assist(one));
    assert_eq!(world.units[&one].order, Order::Idle);
    world.apply_command(HOME, &market(leader));
    world.apply_command(AWAY, &assist(rival));
    for id in [scout, rival, one, one, two, far] {
        world.apply_command(HOME, &assist(id));
    }
    assert_eq!(job(&world).assigned, 3);
    assert!(world.builders_for(HOME, &selected, TILE).is_empty());
    for id in [scout, rival, far] {
        assert_eq!(world.units[&id].order, Order::Idle);
    }
}

#[test]
fn only_arrivals_contribute_and_changing_crews_preserves_fractional_progress() {
    let mut world = market_world();
    let lead = worker_at(&mut world, HOME, TILE);
    let helper = worker_at(&mut world, HOME, (6, 8));
    world.step(&[(HOME, market(lead)), (HOME, assist(helper))]);
    assert_eq!((job(&world).assigned, job(&world).on_site), (2, 1));
    assert_eq!(job(&world).ticks_left, MARKET_BUILD_TICKS - 1);
    for _ in 0..10 * TICKS_PER_SECOND {
        if job(&world).on_site == 2 {
            break;
        }
        world.step(&[]);
    }
    let target = Vec2::from_tile(TILE.0, TILE.1);
    assert_eq!(
        world.labor_at_site(&world.units[&helper]),
        Some((Labor::Build, target))
    );
    world.step(&[]);
    let before = world.construction_sites(HOME).next().unwrap().2;
    let leave = Command::Manage(ManagementOrder::Stop(vec![lead]));
    world.step(&[(HOME, leave)]);
    assert_eq!(job(&world).builder, helper);
    assert_eq!(job(&world).ticks_left, before - 1);
    world.step(&[(HOME, assist(lead))]);
    assert_eq!(world.construction_sites(HOME).next().unwrap().2, before - 3);
    world.units.get_mut(&lead).unwrap().hp = 0;
    world.step(&[]);
    assert_eq!(job(&world).assigned, 1);
    let report = world.step(&[(HOME, Command::Manage(ManagementOrder::Stop(vec![helper])))]);
    assert_eq!(world.construction_sites(HOME).count(), 0);
    assert_eq!(
        report.events,
        vec![(HOME, Event::Refunded(BuildingKind::Market))]
    );
}

#[test]
fn borrowed_builders_return_to_their_jobs_unless_another_citizen_filled_the_slot() {
    for replace in [false, true] {
        let mut world = market_world();
        let farm = world
            .buildings
            .values()
            .find(|b| b.owner == HOME && b.kind == BuildingKind::Farm)
            .unwrap()
            .id;
        let worker = world
            .units
            .values()
            .find(|u| u.order == Order::Work(farm))
            .unwrap()
            .id;
        let helper = worker_at(&mut world, HOME, TILE);
        world.apply_command(HOME, &market(worker));
        world.apply_command(HOME, &assist(helper));
        let capacity = world.worker_slots(farm).unwrap().capacity;
        if replace {
            for _ in 0..capacity {
                worker_at(&mut world, HOME, TILE);
                world.apply_command(
                    HOME,
                    &Command::Manage(ManagementOrder::Staff(Staffing::Fill(farm))),
                );
            }
        }
        elapse(&mut world, MARKET_BUILD_TICKS);
        assert_eq!(world.building_work(HOME).count(), 0);
        let expected = if replace {
            Order::Idle
        } else {
            Order::Work(farm)
        };
        assert_eq!(world.units[&worker].order, expected);
        assert!(world.worker_slots(farm).unwrap().assigned <= capacity);
    }
}

#[test]
fn workers_spread_out_while_building_and_keep_working_on_land() {
    let mut world = market_world();
    let crew = [(10, 10), (10, 10), (10, 10)].map(|tile| worker_at(&mut world, HOME, tile));
    world.step(&[
        (HOME, market(crew[0])),
        (HOME, assist(crew[1])),
        (HOME, assist(crew[2])),
    ]);
    elapse(&mut world, 3 * TICKS_PER_SECOND);
    let positions = crew.map(|id| world.units[&id].pos);
    let site = Vec2::from_tile(TILE.0, TILE.1);
    for (i, &pos) in positions.iter().enumerate() {
        assert!(pos.within(site, FIXED_SCALE * 3 / 2));
        assert!(
            positions[..i]
                .iter()
                .all(|&other| !other.within(pos, FIXED_SCALE / 2))
        );
        assert_eq!(
            world.labor_at_site(&world.units[&crew[i]]),
            Some((Labor::Build, site))
        );
    }
    elapse(&mut world, TICKS_PER_SECOND);
    assert_eq!(crew.map(|id| world.units[&id].pos), positions);
}
