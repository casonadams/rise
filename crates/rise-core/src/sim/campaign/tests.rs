use crate::{
    BuildingKind, Command, EntityId, Order, TICKS_PER_SECOND, TechTrack, UnitKind, World, ai,
    sim::{CAMPAIGN_PLAYER as PLAYER, Chapter, Victory},
};

fn play(world: &mut World, seconds: u32, orders: &[Command]) {
    let spec = world.chapter().expect("campaign chapter").scenario();
    let mut commands: Vec<_> = orders.iter().cloned().map(|cmd| (PLAYER, cmd)).collect();
    for _ in 0..seconds * TICKS_PER_SECOND {
        for &id in world.factions.keys().filter(|&&id| id != PLAYER) {
            commands.extend(
                ai::decide_at_difficulty(world, id, spec.difficulty)
                    .into_iter()
                    .map(|cmd| (id, cmd)),
            );
        }
        world.step(&commands);
        commands.clear();
    }
}

fn unit(world: &World, kind: UnitKind) -> EntityId {
    world
        .units
        .values()
        .find(|u| u.owner == PLAYER && u.kind == kind && u.order == Order::Idle)
        .expect("idle unit")
        .id
}

fn building(world: &World, kind: BuildingKind) -> EntityId {
    world
        .buildings
        .values()
        .find(|b| b.owner == PLAYER && b.kind == kind)
        .expect("operational building")
        .id
}

fn build(builder: EntityId, kind: BuildingKind, tile: (i32, i32)) -> Command {
    Command::Construct {
        builder,
        kind,
        tile,
    }
}

fn won(world: &World) {
    assert_eq!(
        world.winner,
        Some(PLAYER),
        "{:?} {:?}",
        world.objectives().collect::<Vec<_>>(),
        world.factions[&PLAYER].resources
    );
    assert_eq!(world.victory_method(), Some(Victory::Mission));
    assert!(world.objectives().all(|p| p.complete()));
    let gold = world
        .chapter()
        .expect("campaign chapter")
        .scenario()
        .gold_minutes;
    assert!(world.tick.0 <= u64::from(gold * 60 * TICKS_PER_SECOND));
}

#[test]
fn each_chapter_starts_live_and_restarts_with_its_own_map_and_nations() {
    for (index, chapter) in Chapter::ALL.into_iter().enumerate() {
        let mut world = World::new_campaign(chapter, "Player");
        assert_eq!(chapter as usize, index);
        assert_eq!(chapter.next(), Chapter::ALL.get(index + 1).copied());
        let spec = chapter.scenario();
        assert_eq!(world.factions.len(), spec.nations.len());
        assert_eq!(world.factions[&PLAYER].nation, spec.nations[0]);
        let original = world.checksum();
        play(&mut world, 1, &[]);
        assert_eq!(world.winner, None);
        assert_eq!(world.rematch().checksum(), original);
    }
}

#[test]
fn landfall_requires_aging_expanding_and_linking_the_starting_harvest() {
    let mut world = World::new_campaign(Chapter::Landfall, "Player");
    let citizen = unit(&world, UnitKind::Citizen);
    play(
        &mut world,
        40,
        &[
            Command::research(TechTrack::Civic),
            Command::research(TechTrack::Science),
        ],
    );
    play(
        &mut world,
        60,
        &[build(citizen, BuildingKind::City, (16, 8))],
    );
    play(&mut world, 40, &[Command::AdvanceAge]);
    assert_eq!(world.objectives().filter(|o| o.complete()).count(), 2);
    assert_eq!(world.winner, None);
    play(
        &mut world,
        35,
        &[build(citizen, BuildingKind::Granary, (11, 8))],
    );
    won(&world);
}

#[test]
fn crossroads_requires_a_finished_round_trip_and_connected_trade_post() {
    let mut world = World::new_campaign(Chapter::Crossroads, "Player");
    let city = building(&world, BuildingKind::City);
    play(
        &mut world,
        20,
        &[Command::Train {
            building: city,
            kind: UnitKind::Citizen,
        }],
    );
    let worker = unit(&world, UnitKind::Citizen);
    play(
        &mut world,
        50,
        &[build(worker, BuildingKind::City, (16, 8))],
    );
    play(
        &mut world,
        36,
        &[build(worker, BuildingKind::Market, (11, 8))],
    );
    let market = building(&world, BuildingKind::Market);
    play(
        &mut world,
        42,
        &[
            build(worker, BuildingKind::Market, (19, 8)),
            Command::Train {
                building: market,
                kind: UnitKind::Merchant,
            },
            Command::Train {
                building: market,
                kind: UnitKind::Caravan,
            },
        ],
    );
    assert_eq!(world.objectives().filter(|p| p.complete()).count(), 2);
    let merchant = unit(&world, UnitKind::Merchant);
    let site = world.discovered_rares(PLAYER).next().unwrap().id;
    play(
        &mut world,
        35,
        &[Command::DeployMerchant { merchant, site }],
    );
    won(&world);
}

#[test]
fn the_watch_cannot_finish_before_relief_arrives() {
    let mut world = World::new_campaign(Chapter::LongWatch, "Player");
    let city = building(&world, BuildingKind::City);
    play(
        &mut world,
        25,
        &[
            Command::Train {
                building: city,
                kind: UnitKind::Citizen,
            },
            Command::research(TechTrack::Military),
            Command::Build {
                kind: BuildingKind::Mine,
                tile: (5, 8),
            },
        ],
    );
    let worker = unit(&world, UnitKind::Citizen);
    play(
        &mut world,
        30,
        &[build(worker, BuildingKind::Watchtower, (11, 8))],
    );
    let tower = building(&world, BuildingKind::Watchtower);
    let timber = gather(&world, worker, (13, 3));
    play(
        &mut world,
        50,
        &[
            timber,
            Command::Research(crate::ResearchOrder::Allegiance { tower }),
            Command::AdvanceAge,
        ],
    );
    play(
        &mut world,
        52,
        &[build(worker, BuildingKind::Fort, (13, 9))],
    );
    assert_eq!(world.objectives().filter(|p| p.complete()).count(), 2);
    defend_the_passes(&mut world);
    assert_eq!(world.winner, None);
    play(&mut world, 1, &[]);
    won(&world);
}

fn defend_the_passes(world: &mut World) {
    let site = [(8, 11), (4, 10), (8, 13), (3, 6)]
        .into_iter()
        .find(|&tile| world.can_place_building(PLAYER, BuildingKind::Barracks, tile))
        .expect("room for barracks");
    play(
        world,
        4,
        &[Command::Build {
            kind: BuildingKind::Barracks,
            tile: site,
        }],
    );
    let building = building(world, BuildingKind::Barracks);
    let guards = [
        UnitKind::Hoplite,
        UnitKind::Slinger,
        UnitKind::Hoplite,
        UnitKind::Slinger,
    ]
    .map(|kind| Command::Train { building, kind });
    play(world, 26, &guards);
    for _ in 0..4 {
        play(world, 43, &guards);
    }
}

fn gather(world: &World, citizen: EntityId, tile: (i32, i32)) -> Command {
    let node = world
        .nodes
        .values()
        .find(|n| n.pos.to_tile() == tile)
        .expect("opening deposit")
        .id;
    Command::Gather {
        units: vec![citizen],
        node,
    }
}

fn industrial_opening(world: &World) -> Vec<Command> {
    let city = building(world, BuildingKind::City);
    let mut orders = vec![
        Command::Train {
            building: city,
            kind: UnitKind::Citizen
        };
        5
    ];
    orders.extend([(5, 8), (8, 11)].map(|tile| Command::Build {
        kind: BuildingKind::Mine,
        tile,
    }));
    orders
}

fn industrial_projects(world: &World) -> Vec<Command> {
    let workers = free_workers(world);
    let field = world.discovered_oil(PLAYER).next().unwrap();
    vec![
        build(workers[0], BuildingKind::OilWell, field),
        build(workers[1], BuildingKind::Smelter, (11, 8)),
        build(workers[2], BuildingKind::Market, (8, 13)),
        gather(world, workers[3], (13, 3)),
        gather(world, workers[4], (11, 14)),
    ]
}

#[test]
fn foundries_can_finance_modernization_by_exporting_metal() {
    let mut world = World::new_campaign(Chapter::Foundries, "Player");
    let orders = industrial_opening(&world);
    play(&mut world, 20, &orders);
    let projects = industrial_projects(&world);
    play(&mut world, 86, &projects);
    assert_eq!(world.objectives().filter(|p| p.complete()).count(), 2);
    let mut trade = export(crate::ResourceKind::Metal, 5);
    trade.push(Command::AdvanceAge);
    play(&mut world, 70, &trade);
    won(&world);
}

fn free_workers(world: &World) -> Vec<EntityId> {
    world
        .units
        .values()
        .filter(|u| u.owner == PLAYER && u.kind == UnitKind::Citizen && u.order == Order::Idle)
        .map(|u| u.id)
        .collect()
}

fn idle_army(world: &World) -> Vec<EntityId> {
    world
        .units
        .values()
        .filter(|u| u.owner == PLAYER && u.kind.is_combatant() && u.order == Order::Idle)
        .map(|u| u.id)
        .collect()
}

fn infantry(world: &World) -> [Command; 5] {
    let barracks = building(world, BuildingKind::Barracks);
    [
        UnitKind::Hoplite,
        UnitKind::Slinger,
        UnitKind::Hoplite,
        UnitKind::Slinger,
        UnitKind::Hoplite,
    ]
    .map(|kind| Command::Train {
        building: barracks,
        kind,
    })
}

fn supplies(kind: crate::ResourceKind, lots: usize) -> Vec<Command> {
    vec![Command::Manage(crate::ManagementOrder::Trade(crate::Exchange::Buy(kind))); lots]
}

fn raise_infantry(world: &mut World, east: crate::Vec2) -> EntityId {
    let city = building(world, BuildingKind::City);
    let train = Command::Train {
        building: city,
        kind: UnitKind::Citizen,
    };
    let scout = unit(world, UnitKind::Scout);
    play(
        world,
        7,
        &[
            train.clone(),
            train,
            Command::Move {
                units: vec![scout],
                target: east,
            },
            Command::Build {
                kind: BuildingKind::Barracks,
                tile: (11, 8),
            },
            Command::Build {
                kind: BuildingKind::Mine,
                tile: (5, 8),
            },
        ],
    );
    let workers = free_workers(world);
    let mut orders = vec![
        gather(world, workers[0], (11, 14)),
        gather(world, workers[1], (13, 3)),
    ];
    let troops = infantry(world);
    orders.extend(troops.clone());
    play(world, 19, &orders);
    play(world, 18, &troops);
    workers[1]
}

fn march_east(world: &mut World) -> (EntityId, crate::Vec2) {
    let east = crate::Vec2::from_tile(world.map.width - 9, 8);
    let builder = raise_infantry(world, east);
    let enemy = world
        .buildings
        .values()
        .find(|b| b.center() == east && b.kind == BuildingKind::City)
        .unwrap()
        .id;
    assert_ne!(
        world.visibility_at(PLAYER, east.to_tile().0, east.to_tile().1),
        crate::Visibility::Unexplored
    );
    let attack = Command::AttackMove {
        units: idle_army(world),
        target: east,
    };
    play(world, 24, &[attack, Command::research(TechTrack::Military)]);
    let assault = Command::Attack {
        units: idle_army(world),
        target: enemy,
    };
    play(
        world,
        24,
        &[assault, build(builder, BuildingKind::Market, (8, 13))],
    );
    (builder, east)
}

#[test]
fn reckoning_requires_holding_the_annexed_capital_and_defending_home() {
    let mut world = World::new_campaign(Chapter::Reckoning, "Player");
    let (builder, east) = march_east(&mut world);
    let guards = infantry(&world);
    play(&mut world, 24, &guards);
    let mut expansion = supplies(crate::ResourceKind::Timber, 5);
    expansion.push(build(builder, BuildingKind::City, (16, 8)));
    expansion.push(Command::AttackMove {
        units: idle_army(&world),
        target: east,
    });
    play(&mut world, 48, &expansion);
    let mut monument = vec![Command::BuildWonder {
        kind: crate::WonderKind::Colosseum,
        tile: (8, 11),
    }];
    monument.extend(guards.clone());
    play(&mut world, 24, &monument);
    play(&mut world, 24, &guards);
    assert_eq!(world.winner, None);
    assert!(world.capital_sieges().any(|s| s.occupier == PLAYER));
    let mut relief = supplies(crate::ResourceKind::Food, 4);
    relief.extend(guards.clone());
    play(&mut world, 24, &relief);
    play(&mut world, 48, &guards);
    play(&mut world, 80, &guards);
    won(&world);
}

fn export(resource: crate::ResourceKind, lots: usize) -> Vec<Command> {
    vec![
        Command::Manage(crate::ManagementOrder::Trade(crate::Exchange::Sell(
            resource
        )));
        lots
    ]
}

fn science_budget(world: &World) -> Vec<Command> {
    use crate::ResourceKind;
    let mut orders = Vec::new();
    let side = &world.factions[&PLAYER];
    if side.resources.metal > 660 || side.resources.wealth < 250 {
        orders.extend(export(ResourceKind::Metal, 3));
    }
    if side.age == crate::Age::Modern && side.resources.oil > 600 && side.resources.timber < 400 {
        orders.extend(export(ResourceKind::Oil, 4));
        orders.extend(supplies(ResourceKind::Timber, 2));
    }
    if side.tech.science < crate::MAX_TECH_LEVEL {
        orders.push(Command::research(TechTrack::Science));
    } else if side.age != crate::Age::Information {
        orders.push(Command::AdvanceAge);
    }
    orders
}

fn prepare_assembly(world: &mut World) {
    let mut opening = industrial_opening(world);
    opening.push(Command::assign(
        vec![unit(world, UnitKind::Scout)],
        crate::Maneuver::Explore,
    ));
    opening.push(Command::research(TechTrack::Science));
    play(world, 20, &opening);
    let mut district = industrial_projects(world);
    district.push(Command::research(TechTrack::Science));
    play(world, 46, &district);
    let mut arm = science_budget(world);
    arm.push(Command::BuildWonder {
        kind: crate::WonderKind::Colossus,
        tile: (5, 3),
    });
    arm.push(Command::Build {
        kind: BuildingKind::Barracks,
        tile: (13, 8),
    });
    play(world, 20, &arm);
    let mut claim = science_budget(world);
    claim.push(Command::SetRally {
        building: building(world, BuildingKind::Barracks),
        target: world.buildings[&building(world, BuildingKind::City)].center(),
    });
    claim.push(Command::BuildWonder {
        kind: crate::WonderKind::Colosseum,
        tile: (6, 14),
    });
    play(world, 20, &claim);
    assert_eq!(world.wonder_points(PLAYER), 6);
}

fn reinforce_libraries(world: &World, orders: &mut Vec<Command>) {
    use crate::{Exchange, ResourceKind};
    orders.extend(export(ResourceKind::Oil, 5));
    let lot = world
        .trade_quote(PLAYER, Exchange::Buy(ResourceKind::Timber))
        .unwrap()
        .receives
        .timber;
    let boards = (700 - world.factions[&PLAYER].resources.timber).max(0);
    orders.extend(supplies(ResourceKind::Timber, (boards / lot) as usize));
    let plots = [
        (3, 3),
        (2, 6),
        (2, 9),
        (7, 3),
        (8, 1),
        (1, 1),
        (4, 13),
        (3, 11),
    ];
    orders.extend(
        plots
            .into_iter()
            .filter(|&tile| world.can_place_building(PLAYER, BuildingKind::Library, tile))
            .map(|tile| Command::Build {
                kind: BuildingKind::Library,
                tile,
            }),
    );
}

fn guard_southern_fort(world: &World) -> Option<Command> {
    let target = world
        .buildings
        .values()
        .find(|b| b.owner == PLAYER && b.kind == BuildingKind::Fort)?
        .center();
    let (on_post, reserves): (Vec<_>, Vec<_>) = idle_army(world)
        .into_iter()
        .partition(|id| world.units[id].pos.within(target, 4 * crate::FIXED_SCALE));
    let needed = 4usize.saturating_sub(on_post.len());
    let units: Vec<_> = reserves.into_iter().take(needed).collect();
    (!units.is_empty()).then_some(Command::AttackMove { units, target })
}

#[test]
fn assembly_can_be_won_by_science_against_five_veteran_rivals() {
    let mut world = World::new_campaign(Chapter::Assembly, "Player");
    prepare_assembly(&mut world);
    let crew = free_workers(&world);
    let tile = (12, 14);
    world.apply_command(PLAYER, &build(crew[0], BuildingKind::Fort, tile));
    for &worker in &crew[1..crate::sim::CREW_LIMIT] {
        world.apply_command(PLAYER, &Command::assist(worker, tile));
    }
    assert!(
        world
            .building_work(PLAYER)
            .any(|job| job.tile == tile && job.assigned == crate::sim::CREW_LIMIT)
    );
    assert!(
        world
            .construction_sites(PLAYER)
            .any(|(kind, tile, _)| kind == BuildingKind::Fort && tile == (12, 14))
    );
    let troops = infantry(&world);
    let gold = Chapter::Assembly.scenario().gold_minutes;
    let deadline = u64::from(gold * 60 * TICKS_PER_SECOND);
    while world.winner.is_none() && world.tick.0 < deadline {
        let mut orders = science_budget(&world);
        orders.extend(guard_southern_fort(&world));
        let late = world.factions[&PLAYER].age == crate::Age::Information;
        if late && world.library_count(PLAYER) < 5 {
            reinforce_libraries(&world, &mut orders);
        }
        let defenders = world
            .units
            .values()
            .filter(|u| u.owner == PLAYER && u.kind.is_combatant())
            .count();
        let guard = if late { 14 } else { 7 };
        if world.tick.0 >= u64::from(126 * TICKS_PER_SECOND) && defenders < guard {
            orders.extend_from_slice(&troops[..4]);
        }
        play(&mut world, 20, &orders);
    }
    assert_eq!(
        world.buildings[&building(&world, BuildingKind::Fort)].tile,
        (12, 14)
    );
    assert_eq!(world.factions[&PLAYER].age, crate::Age::Information);
    assert_eq!(world.winner, Some(PLAYER));
    assert_eq!(world.victory_method(), Some(Victory::Science));
    assert!(world.tick.0 <= deadline);
}

fn train(building: EntityId, kind: UnitKind) -> Command {
    Command::Train { building, kind }
}

fn objective_center(world: &World) -> crate::Vec2 {
    world.mission_zone().expect("marked landing").center
}

#[test]
fn lifeline_needs_working_boats_and_an_overseas_round_trip() {
    let mut world = World::new_campaign(Chapter::Lifeline, "Player");
    let capital = building(&world, BuildingKind::City);
    let destination = objective_center(&world);
    let shore = (19, 12);
    let first = [
        train(capital, UnitKind::Citizen),
        build(unit(&world, UnitKind::Citizen), BuildingKind::Harbor, shore),
        Command::Move {
            units: vec![unit(&world, UnitKind::Scout)],
            target: destination,
        },
    ];
    play(&mut world, 28, &first);
    let dock = building(&world, BuildingKind::Harbor);
    let settler = unit(&world, UnitKind::Citizen);
    let boat = train(dock, UnitKind::FishingBoat);
    play(
        &mut world,
        64,
        &[
            boat.clone(),
            boat,
            build(settler, BuildingKind::City, destination.to_tile()),
        ],
    );
    assert_eq!(
        world.objectives().map(|p| p.amount).collect::<Vec<_>>(),
        [2, 1, 0]
    );
    let quay = world
        .coastal_sites(PLAYER)
        .find(|&p| !world.map.same_landmass(shore, p))
        .expect("new coast");
    play(
        &mut world,
        30,
        &[build(settler, BuildingKind::Harbor, quay)],
    );
    assert_eq!(world.winner, None);
    play(&mut world, 80, &[train(dock, UnitKind::TradeShip)]);
    won(&world);
}

fn establish_bridgehead() -> World {
    let mut world = World::new_campaign(Chapter::Bridgehead, "Player");
    let target = objective_center(&world);
    let worker = train(building(&world, BuildingKind::City), UnitKind::Citizen);
    let first = [
        worker.clone(),
        worker,
        Command::Move {
            units: vec![unit(&world, UnitKind::Scout)],
            target,
        },
        Command::Build {
            kind: BuildingKind::Barracks,
            tile: (13, 8),
        },
    ];
    play(&mut world, 22, &first);
    let settler = unit(&world, UnitKind::Citizen);
    let barracks = building(&world, BuildingKind::Barracks);
    let (x, y) = target.to_tile();
    let mut second = vec![
        build(settler, BuildingKind::City, (x, y)),
        Command::SetRally {
            building: barracks,
            target,
        },
    ];
    for _ in 0..2 {
        second.extend([UnitKind::Hoplite, UnitKind::Slinger].map(|kind| train(barracks, kind)));
    }
    play(&mut world, 68, &second);
    play(
        &mut world,
        34,
        &[build(settler, BuildingKind::Fort, (x + 2, y))],
    );
    world
}

#[test]
fn the_bridgehead_must_be_defended_without_interruption_even_across_a_save() {
    let mut world = establish_bridgehead();
    let hold = |w: &World| w.objectives().last().unwrap().amount;
    assert!(hold(&world) > 0);
    let mut contested = world.clone();
    let target = objective_center(&world);
    contested.spawn_unit(crate::FactionId(1), UnitKind::Siege, target);
    contested.step(&[]);
    assert_eq!(hold(&contested), 0);
    assert_eq!(contested.winner, None);
    let mut empty = world.clone();
    let squad = empty
        .units
        .values()
        .filter(|u| u.owner == PLAYER && u.kind.is_land_combatant())
        .map(|u| u.id)
        .collect();
    play(
        &mut empty,
        10,
        &[Command::Move {
            units: squad,
            target: crate::Vec2::from_tile(8, 8),
        }],
    );
    assert_eq!(hold(&empty), 0);
    let mut restored = postcard::from_bytes(&postcard::to_allocvec(&world).unwrap()).unwrap();
    for game in [&mut world, &mut restored] {
        play(game, 80, &[]);
        won(game);
    }
    assert_eq!(world.checksum(), restored.checksum());
}
