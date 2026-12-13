use crate::{
    Age, Command, FactionId, Nation, Order, Terrain, UnitKind, Vec2, World,
    sim::{Landscape, Opening, Skirmish},
};
const HOME: FactionId = FactionId(0);

fn setup(landscape: Landscape) -> World {
    World::new_game(
        414,
        &[("Home", Nation::Rome), ("Rival", Nation::Greece)],
        Skirmish::new(landscape, Opening::Ancient),
    )
}

#[test]
fn a_squad_routes_over_a_bridge_and_can_be_resumed_mid_journey() {
    let mut world = setup(Landscape::Riverlands);
    let ids: Vec<_> = (0..6)
        .map(|i| world.spawn_unit(HOME, UnitKind::Hoplite, Vec2::from_tile(9 + i, 16)))
        .collect();
    let target = Vec2::from_tile(39, 16);
    world.apply_command(
        HOME,
        &Command::Move {
            units: ids.clone(),
            target,
        },
    );
    let mut crossed = std::collections::BTreeSet::new();
    for tick in 0..600 {
        world.step(&[]);
        for id in &ids {
            let (x, y) = world.units[id].pos.to_tile();
            let ground = world.map.terrain_at(x, y);
            assert_ne!(ground, Terrain::Water, "{tick} {x} {y}");
            if ground == Terrain::Bridge {
                crossed.insert(*id);
            }
        }
        if tick == 110 {
            let mut restored: World =
                postcard::from_bytes(&postcard::to_allocvec(&world).unwrap()).unwrap();
            let mut continued = world.clone();
            for _ in 0..220 {
                restored.step(&[]);
                continued.step(&[]);
            }
            assert_eq!(restored.checksum(), continued.checksum());
        }
    }
    assert_eq!(crossed.len(), ids.len());
    for id in ids {
        assert_eq!(world.units[&id].order, Order::Idle);
        assert!(world.units[&id].pos.distance(target) < 2 * crate::FIXED_SCALE);
    }
}

#[test]
fn orders_on_the_river_bank_resolve_to_a_legal_stop() {
    let mut world = setup(Landscape::Riverlands);
    let id = world.spawn_unit(HOME, UnitKind::Scout, Vec2::from_tile(10, 16));
    let target = Vec2::from_tile(24, 16);
    world.apply_command(
        HOME,
        &Command::Move {
            units: vec![id],
            target,
        },
    );
    for _ in 0..500 {
        world.step(&[]);
    }
    let unit = &world.units[&id];
    let (x, y) = unit.pos.to_tile();
    assert!(world.map.is_passable(x, y));
    assert!(unit.pos.distance(target) <= 5 * crate::FIXED_SCALE);
    assert_eq!(unit.order, Order::Idle);
}

#[test]
fn a_crossing_is_slow_and_the_unit_disembarks_automatically() {
    let mut world = setup(Landscape::Archipelago);
    let id = world.spawn_unit(HOME, UnitKind::Citizen, Vec2::from_tile(10, 10));
    let target = Vec2::from_tile(32, 10);
    world.apply_command(
        HOME,
        &Command::Move {
            units: vec![id],
            target,
        },
    );
    let mut ferried = false;
    for _ in 0..700 {
        let old = world.units[&id].pos;
        let (x, y) = old.to_tile();
        let aboard = world.map.terrain_at(x, y) == Terrain::Water;
        world.step(&[]);
        if aboard {
            ferried = true;
            assert!(
                world.units[&id].pos.distance(old)
                    < UnitKind::Citizen.spec_in(Age::Ancient).speed_per_tick
            );
        }
    }
    assert!(ferried);
    assert_eq!(world.units[&id].pos, target);
    assert_eq!(world.units[&id].order, Order::Idle);
}

#[test]
fn builders_walk_to_the_crossing_before_starting_the_new_city() {
    let mut world = setup(Landscape::Riverlands);
    world.factions.get_mut(&HOME).unwrap().tech.civic = 1;
    let id = world.spawn_unit(HOME, UnitKind::Citizen, Vec2::from_tile(10, 16));
    let tile = (37, 16);
    world.spawn_unit(HOME, UnitKind::Scout, Vec2::from_tile(tile.0, tile.1));
    world.recompute_vision();
    world.apply_command(
        HOME,
        &Command::Construct {
            builder: id,
            kind: crate::BuildingKind::City,
            tile,
        },
    );
    assert_eq!(world.units[&id].order, Order::Construct);
    for _ in 0..1100 {
        world.step(&[]);
        let (x, y) = world.units[&id].pos.to_tile();
        assert_ne!(world.map.terrain_at(x, y), Terrain::Water);
    }
    assert_eq!(world.city_count(HOME), 2);
}

#[test]
fn embarked_infantry_have_to_land_to_engage_a_guard() {
    let mut world = setup(Landscape::Archipelago);
    let bank = (12..24).find(|&x| !world.map.is_passable(x, 10)).unwrap();
    let archer = world.spawn_unit(HOME, UnitKind::Slinger, Vec2::from_tile(bank, 10));
    let guard = world.spawn_unit(
        FactionId(1),
        UnitKind::Citizen,
        Vec2::from_tile(bank - 2, 10),
    );
    world.recompute_vision();
    let hp = world.units[&guard].hp;
    world.step(&[(
        HOME,
        Command::Attack {
            units: vec![archer],
            target: guard,
        },
    )]);
    assert_eq!(world.units[&guard].hp, hp);
    for _ in 0..80 {
        let in_transit = world.embarked(&world.units[&archer]);
        world.step(&[]);
        if world.units[&guard].hp < hp {
            assert!(!in_transit);
            break;
        }
    }
    assert!(world.units[&guard].hp < hp);
    assert!(!world.embarked(&world.units[&archer]));
}

#[test]
fn a_planned_route_shows_the_bridge_before_time_advances() {
    let mut world = setup(Landscape::Riverlands);
    let id = world.spawn_unit(HOME, UnitKind::Hoplite, Vec2::from_tile(12, 16));
    let target = Vec2::from_tile(36, 16);
    world.apply_command(
        HOME,
        &Command::Move {
            units: vec![id],
            target,
        },
    );
    let course = world.waypoints(id).collect::<Vec<_>>();
    assert_eq!(course.last(), Some(&target));
    assert!(course.len() > 1);
    let other = Vec2::from_tile(12, 19);
    world.apply_command(
        HOME,
        &Command::Move {
            units: vec![id],
            target: other,
        },
    );
    assert_eq!(world.waypoints(id).collect::<Vec<_>>(), [other]);
    assert_eq!(world.tick.0, 0);
}

#[test]
fn fleets_can_steer_around_land_to_every_edge_of_the_chart() {
    for landscape in [Landscape::Archipelago, Landscape::Riverlands] {
        let mut world = setup(landscape);
        let (w, h) = (world.map.width - 1, world.map.height - 1);
        let mut voyages = Vec::new();
        for (x, y) in [(0, 0), (w, 0), (w, h), (0, h), (w / 2, 0), (0, h / 2)] {
            let target = Vec2::from_tile(w - x, h - y);
            let id = world.spawn_unit(HOME, UnitKind::Warship, Vec2::from_tile(x, y));
            world.apply_command(
                HOME,
                &Command::Move {
                    units: vec![id],
                    target,
                },
            );
            voyages.push((id, target));
        }
        for _ in 0..2400 {
            world.step(&[]);
            for &(id, _) in &voyages {
                let (x, y) = world.units[&id].pos.to_tile();
                assert!(world.map.navigable(x, y));
            }
            if voyages
                .iter()
                .all(|(id, _)| world.units[id].order == Order::Idle)
            {
                break;
            }
        }
        for (id, target) in voyages {
            assert_eq!(world.units[&id].pos, target, "{landscape:?} {id:?}");
        }
    }
}

#[test]
fn ships_disengage_from_inland_targets_beyond_shore_range() {
    let mut world = setup(Landscape::Archipelago);
    let rival = FactionId(1);
    let victim = world.spawn_unit(rival, UnitKind::Citizen, Vec2::from_tile(10, 10));
    let position = Vec2::from_tile(22, 10);
    let ship = world.spawn_unit(HOME, UnitKind::Warship, position);
    world.recompute_vision();
    world.step(&[(
        HOME,
        Command::Attack {
            units: vec![ship],
            target: victim,
        },
    )]);
    assert_eq!(world.units[&ship].order, Order::Idle);
    assert_eq!(world.units[&ship].pos, position);
}

#[test]
fn infantry_on_watch_never_embark_to_chase_a_boat() {
    let mut world = setup(Landscape::Archipelago);
    let bank = (12..24).find(|&x| !world.map.is_passable(x, 10)).unwrap();
    let position = Vec2::from_tile(bank - 1, 10);
    let guard = world.spawn_unit(HOME, UnitKind::Hoplite, position);
    world.spawn_unit(
        FactionId(1),
        UnitKind::TradeShip,
        Vec2::from_tile(bank + 2, 10),
    );
    world.recompute_vision();
    for _ in 0..50 {
        world.step(&[]);
    }
    assert_eq!(world.units[&guard].order, Order::Idle);
    assert_eq!(world.units[&guard].pos, position);
}

#[test]
fn a_unit_that_drifts_to_a_shore_corner_rejoins_its_course() {
    use Landscape::{Archipelago, Riverlands};
    use UnitKind::{Citizen, Warship};
    for (seed, map, kind, (x, y), (u, v)) in [
        (1, Riverlands, Citizen, (7312, 20487), (36254, 36785)),
        (2, Riverlands, Citizen, (2368, 41267), (30713, 29157)),
        (3, Riverlands, Warship, (21809, 1742), (23102, 43811)),
        (4, Archipelago, Warship, (3828, 40909), (41038, 30616)),
        (5, Archipelago, Warship, (14221, 2572), (62478, 5588)),
        (6, Archipelago, Warship, (2084, 7983), (13011, 45772)),
        (6, Archipelago, Warship, (61842, 46258), (2120, 37048)),
        (6, Riverlands, Citizen, (4075, 21751), (38214, 24060)),
        (8, Archipelago, Warship, (1137, 40724), (3918, 4029)),
        (8, Archipelago, Warship, (19734, 44229), (20133, 7387)),
        (10, Archipelago, Warship, (12259, 61069), (63006, 61740)),
        (11, Archipelago, Warship, (4918, 519), (36433, 61956)),
        (12, Archipelago, Warship, (24571, 56245), (1496, 15507)),
    ] {
        let mut world = World::new_game(
            seed,
            &[("One", Nation::Rome), ("Two", Nation::China)],
            Skirmish::new(map, Opening::Classical),
        );
        let start = Vec2::new(x, y);
        let target = Vec2::new(u, v);
        let id = world.spawn_unit(HOME, kind, start);
        world.apply_command(
            HOME,
            &Command::Move {
                units: vec![id],
                target,
            },
        );
        for _ in 0..1500 {
            world.step(&[]);
            let unit = &world.units[&id];
            let (tx, ty) = unit.pos.to_tile();
            if kind.is_vessel() {
                assert!(world.map.navigable(tx, ty));
            } else {
                assert!(world.map.is_passable(tx, ty));
            }
            if unit.order == Order::Idle {
                break;
            }
        }
        assert_eq!(
            world.units[&id].pos, target,
            "{map:?} {seed} {kind:?} from {start:?}"
        );
    }
}

#[test]
fn stopping_or_holding_immediately_clears_a_planned_crossing() {
    use crate::{ManagementOrder, Maneuver};
    let mut world = setup(Landscape::Riverlands);
    let id = world.spawn_unit(HOME, UnitKind::Hoplite, Vec2::from_tile(12, 16));
    for action in [
        ManagementOrder::Stop(vec![id]),
        ManagementOrder::Assign {
            units: vec![id],
            maneuver: Maneuver::Hold,
        },
    ] {
        world.apply_command(
            HOME,
            &Command::Move {
                units: vec![id],
                target: Vec2::from_tile(34, 16),
            },
        );
        assert!(world.waypoints(id).count() > 1);
        world.apply_command(HOME, &Command::Manage(action));
        assert_eq!(world.waypoints(id).next(), None);
    }
}

#[test]
fn changing_a_citizens_job_replaces_the_planned_route_even_before_the_next_tick() {
    use crate::{BuildingKind, ManagementOrder, ShelterOrder};
    let mut world = setup(Landscape::Riverlands);
    let worker = world.spawn_unit(HOME, UnitKind::Citizen, Vec2::from_tile(12, 16));
    let units = vec![worker];
    let site = world.spawn_building(HOME, BuildingKind::Farm, (8, 12));
    let city = world.capitals[&HOME];
    let deposit = world.known_deposits(HOME).next().unwrap();
    let plot = (11, 8);
    assert!(world.can_start_construction(HOME, worker, BuildingKind::Watchtower, plot));
    let reroute = Command::Move {
        units: units.clone(),
        target: Vec2::from_tile(34, 16),
    };
    let jobs = [
        (
            Command::Gather {
                units: units.clone(),
                node: deposit.id,
            },
            deposit.pos,
        ),
        (
            Command::Work {
                units: units.clone(),
                building: site,
            },
            world.buildings[&site].center(),
        ),
        (
            Command::Shelter {
                city,
                order: ShelterOrder::Enter(units),
            },
            world.buildings[&city].center(),
        ),
        (
            Command::Construct {
                builder: worker,
                kind: BuildingKind::Watchtower,
                tile: plot,
            },
            Vec2::from_tile(plot.0, plot.1),
        ),
    ];
    for (order, expected) in jobs {
        world.apply_command(HOME, &reroute);
        assert!(world.waypoints(worker).count() > 1);
        world.apply_command(HOME, &order);
        assert_eq!(world.waypoints(worker).last(), Some(expected), "{order:?}");
        if let Command::Work { building, .. } = order {
            world.apply_command(
                HOME,
                &Command::Manage(ManagementOrder::Staff(crate::Staffing::Release(building))),
            );
            assert_eq!(world.waypoints(worker).next(), None);
        }
    }
}

#[test]
fn a_queued_route_previews_each_bridge_on_both_legs_before_moving() {
    use crate::sim::{March, MarchMode, Queueing};
    let mut world = setup(Landscape::Riverlands);
    let start = Vec2::from_tile(12, 16);
    let far = Vec2::from_tile(36, 16);
    let id = world.spawn_unit(HOME, UnitKind::Hoplite, start);
    let mut independent = world.clone();
    independent.units.get_mut(&id).unwrap().pos = far;
    independent.apply_command(
        HOME,
        &Command::Move {
            units: vec![id],
            target: start,
        },
    );
    let inward = independent.waypoints(id).collect::<Vec<_>>();
    world.apply_command(
        HOME,
        &Command::Move {
            units: vec![id],
            target: far,
        },
    );
    let mut expected = world.waypoints(id).collect::<Vec<_>>();
    assert!(inward.len() > 1 && expected.len() > 1);
    let back = March {
        queueing: Queueing::Append,
        ..March::new(start, MarchMode::Move)
    };
    world.apply_command(HOME, &back.command(vec![id]));
    expected.extend(inward);
    assert_eq!(world.waypoints(id).collect::<Vec<_>>(), expected);
    assert_eq!(world.tick.0, 0);
    for _ in 0..120 * crate::TICKS_PER_SECOND {
        world.step(&[]);
        if world.units[&id].order == Order::Idle {
            break;
        }
    }
    assert_eq!(world.units[&id].pos, start);
    assert_eq!(world.waypoints(id).next(), None);
}
