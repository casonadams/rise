use super::{Difficulty, decide_at_difficulty};
use crate::{
    Age, BuildingKind, Command, FactionId, Nation, Order, TICKS_PER_SECOND, UnitKind, World,
    sim::{Opening, Skirmish},
};

const AI: FactionId = FactionId(0);

fn observe(opening: Opening, seconds: u32) -> World {
    observe_seed(opening, seconds, 177)
}

fn observe_seed(opening: Opening, seconds: u32, seed: u64) -> World {
    let rules = Skirmish {
        opening,
        ..Skirmish::default()
    };
    let mut world = World::new_game(seed, &[("A", Nation::Greece), ("B", Nation::Japan)], rules);
    for _ in 0..seconds * TICKS_PER_SECOND {
        let orders: Vec<_> = decide_at_difficulty(&world, AI, Difficulty::Relaxed)
            .into_iter()
            .map(|cmd| (AI, cmd))
            .collect();
        assert!(
            !orders
                .iter()
                .any(|(_, cmd)| matches!(cmd, Command::Attack { .. }))
        );
        world.step(&orders);
    }
    world
}

#[test]
fn a_classical_rival_opens_trade_and_fields_mixed_troops_without_a_rush() {
    let world = observe(Opening::Classical, 400);
    let faction = &world.factions[&AI];
    let sites: Vec<_> = world
        .buildings
        .values()
        .filter(|b| b.owner == AI)
        .map(|b| b.kind)
        .collect();
    assert!(faction.council.has(crate::sim::Law::ScholarsCourt));
    assert!(faction.age >= Age::Medieval, "{faction:?} {sites:?}");
    for kind in [
        BuildingKind::Mine,
        BuildingKind::Market,
        BuildingKind::Stable,
    ] {
        assert!(sites.contains(&kind), "{kind:?} missing from {sites:?}");
    }
    let units: Vec<_> = world.units.values().filter(|u| u.owner == AI).collect();
    for kind in [UnitKind::Hoplite, UnitKind::Slinger, UnitKind::Cavalry] {
        assert!(
            units.iter().any(|u| u.kind == kind),
            "no {kind:?}, {faction:?}"
        );
    }
    assert!(units.iter().any(|u| matches!(u.order, Order::Trade(_))));
    assert!(world.connected_rares(AI).next().is_some());
}

#[test]
fn an_industrial_rival_exploits_oil_and_modernizes_its_economy() {
    let world = observe(Opening::Industrial, 400);
    let faction = &world.factions[&AI];
    let sites: Vec<_> = world
        .buildings
        .values()
        .filter(|b| b.owner == AI)
        .map(|b| b.kind)
        .collect();
    assert!(
        faction.council.has(crate::sim::Law::PublicSchools),
        "{faction:?}"
    );
    assert!(sites.contains(&BuildingKind::OilWell), "{sites:?}");
    assert!(faction.age >= Age::Modern, "{faction:?}, {sites:?}");
}

#[test]
fn a_growing_empire_develops_its_provinces_and_spreads_its_libraries() {
    let world = observe(Opening::Industrial, 400);
    let provinces = world
        .buildings
        .values()
        .filter(|b| b.owner == AI && b.kind == BuildingKind::City && !world.is_capital(b.id))
        .filter_map(|b| world.city_development(b.id))
        .collect::<Vec<_>>();
    assert!(
        provinces
            .iter()
            .any(|d| d.tier() >= crate::sim::CityTier::City),
        "{provinces:?}"
    );
    assert!(
        provinces
            .iter()
            .filter(|d| d.includes(BuildingKind::Library))
            .count()
            >= 2
    );
}

#[test]
fn a_rival_groups_its_mines_under_one_smelter_even_with_an_outlying_deposit() {
    let world = observe_seed(Opening::Industrial, 400, 41);
    let smelter = world
        .buildings
        .values()
        .find(|b| b.owner == AI && b.kind == BuildingKind::Smelter)
        .unwrap();
    let effect = world.district_effect(smelter.id).unwrap();
    assert!(effect.active);
    assert_eq!(effect.producers, 2);
}

#[test]
fn jobless_citizens_return_to_idle_workplaces_when_deposits_run_out() {
    let mut world = World::new_skirmish(41, &["A", "B"]);
    world.nodes.clear();
    for worker in world
        .units
        .values_mut()
        .filter(|u| u.owner == AI && u.kind == UnitKind::Citizen)
    {
        worker.order = Order::Idle;
    }
    let orders: Vec<_> = decide_at_difficulty(&world, AI, Difficulty::Standard)
        .into_iter()
        .map(|order| (AI, order))
        .collect();
    world.step(&orders);
    for site in world
        .buildings
        .values()
        .filter(|b| b.owner == AI && b.kind.worker_resource().is_some())
    {
        assert!(
            world.worker_slots(site.id).unwrap().assigned > 0,
            "{site:?}"
        );
    }
}

fn trade_hub() -> World {
    let mut world = World::new_game(
        17,
        &[("A", Nation::Greece), ("B", Nation::Japan)],
        Skirmish {
            opening: Opening::Classical,
            ..Skirmish::default()
        },
    );
    let worker = world
        .units
        .values()
        .find(|u| u.owner == AI && u.kind == UnitKind::Citizen)
        .unwrap()
        .id;
    world.step(&[(
        AI,
        Command::Construct {
            builder: worker,
            kind: BuildingKind::Market,
            tile: (8, 11),
        },
    )]);
    for _ in 1..40 * TICKS_PER_SECOND {
        world.step(&[]);
    }
    world
}

#[test]
fn a_rival_barters_excess_iron_to_fund_a_food_shortage() {
    use crate::{Exchange, ManagementOrder, ResourceKind, Resources};
    let mut world = trade_hub();
    assert!(
        world
            .trade_quote(AI, Exchange::Buy(ResourceKind::Food))
            .is_some()
    );
    world.factions.get_mut(&AI).unwrap().resources = Resources::new(0, 0, 500, 0, 500, 0);
    for kind in [
        Exchange::Sell(ResourceKind::Metal),
        Exchange::Sell(ResourceKind::Metal),
        Exchange::Buy(ResourceKind::Food),
    ] {
        let orders = decide_at_difficulty(&world, AI, Difficulty::Standard);
        assert!(
            orders.contains(&Command::Manage(ManagementOrder::Trade(kind))),
            "{orders:?}"
        );
        world.step(
            &orders
                .into_iter()
                .map(|order| (AI, order))
                .collect::<Vec<_>>(),
        );
        for _ in 1..40 {
            world.step(&[]);
        }
    }
    assert!(
        decide_at_difficulty(&world, AI, Difficulty::Standard)
            .iter()
            .any(|c| matches!(
                c,
                Command::Train {
                    kind: UnitKind::Citizen,
                    ..
                }
            ))
    );
}

fn reconnoitered_army() -> World {
    let mut world = World::new_skirmish(74, &["West", "South", "East"]);
    for city in world
        .buildings
        .values()
        .filter(|b| b.kind == BuildingKind::City)
    {
        world
            .vision
            .get_mut(&AI)
            .unwrap()
            .reveal_circle(&world.map, city.tile.0, city.tile.1, 1);
    }
    for u in world.units.values_mut().filter(|u| u.owner == AI).take(3) {
        u.kind = UnitKind::Hoplite;
        u.order = Order::Idle;
    }
    world
}

#[test]
fn rival_armies_prioritize_a_nearby_capital_over_lower_entity_ids() {
    let world = reconnoitered_army();
    let target = world
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::City && b.owner == FactionId(2))
        .unwrap()
        .id;
    assert!(
        decide_at_difficulty(&world, AI, Difficulty::Veteran)
            .iter()
            .any(|c| matches!(c,Command::Attack{target:id,..} if *id==target))
    );
}

#[test]
fn a_medieval_army_waits_for_reinforcements_between_expeditions() {
    let mut world = reconnoitered_army();
    world.factions.get_mut(&AI).unwrap().age = Age::Medieval;
    let attack = |world: &World| {
        decide_at_difficulty(world, AI, Difficulty::Veteran)
            .iter()
            .any(|c| matches!(c, Command::Attack { .. }))
    };
    assert!(!attack(&world));
    for u in world.units.values_mut().filter(|u| u.owner == AI) {
        u.kind = UnitKind::Hoplite;
        u.order = Order::Idle;
    }
    assert!(attack(&world));
}

#[test]
fn the_science_leader_keeps_the_garrison_home_during_its_countdown() {
    let world = science_countdown();
    let commands = decide_at_difficulty(&world, AI, Difficulty::Veteran);
    assert!(
        commands
            .iter()
            .all(|cmd| !matches!(cmd, Command::Attack { .. })),
        "{commands:?}"
    );
}

#[test]
fn an_unopposed_expansionist_can_win_territory_without_launching_an_attack() {
    let settings = Skirmish {
        opening: Opening::Industrial,
        ..Skirmish::default()
    };
    let mut game = World::new_game(41, &[("A", Nation::Persia), ("B", Nation::Rome)], settings);
    for _ in 0..(650 * TICKS_PER_SECOND) {
        let commands: Vec<_> = decide_at_difficulty(&game, AI, Difficulty::Standard)
            .into_iter()
            .filter(|order| !matches!(order, Command::Attack { .. }))
            .map(|c| (AI, c))
            .collect();
        game.step(&commands);
        if game.winner.is_some() {
            break;
        }
    }
    assert_eq!(
        game.victory_method(),
        Some(crate::sim::Victory::Territory),
        "city count {} and {} percent",
        game.city_count(AI),
        game.territory_percent(AI)
    );
    assert_eq!(game.winner, Some(AI));
}

#[test]
fn industrial_settlers_claim_distinct_districts_before_filling_in_their_capital() {
    let settings = Skirmish {
        opening: Opening::Industrial,
        ..Skirmish::default()
    };
    let mut world = World::new_game(41, &[("A", Nation::Persia), ("B", Nation::Japan)], settings);
    for _ in 0..300 * TICKS_PER_SECOND {
        let commands: Vec<_> = world
            .factions
            .keys()
            .flat_map(|&id| {
                decide_at_difficulty(&world, id, Difficulty::Relaxed)
                    .into_iter()
                    .map(move |c| (id, c))
            })
            .collect();
        world.step(&commands);
        if world.city_count(AI) >= 4 {
            break;
        }
    }
    let cities: Vec<_> = world
        .buildings
        .values()
        .filter(|b| b.owner == AI && b.kind == BuildingKind::City)
        .map(|b| b.center())
        .collect();
    assert!(cities.len() >= 4, "{cities:?}");
    let min = i64::from(crate::sim::CITY_ECONOMIC_RADIUS * 2).pow(2);
    for (i, city) in cities.iter().enumerate().skip(2) {
        assert!(
            cities[..i].iter().all(|c| city.distance_sq(*c) >= min),
            "{cities:?}"
        );
    }
}

fn expedition() -> (World, crate::EntityId, crate::EntityId) {
    let mut world = World::new_skirmish(78, &["Leader", "Rival"]);
    let target = world
        .buildings
        .values()
        .find(|b| b.owner != AI && b.kind == BuildingKind::City)
        .unwrap()
        .center();
    let mut home = world.units.values_mut().filter(|u| u.owner == AI);
    let scout = home.find(|u| u.kind == UnitKind::Scout).unwrap();
    scout.pos = target;
    let mut citizens = world
        .units
        .values_mut()
        .filter(|u| u.owner == AI && u.kind == UnitKind::Citizen);
    let wagon = citizens.next().unwrap();
    wagon.kind = UnitKind::SupplyWagon;
    wagon.order = Order::Idle;
    let wagon = wagon.id;
    let mut infantry = Vec::new();
    for u in citizens.take(3) {
        u.kind = UnitKind::Hoplite;
        u.order = Order::Idle;
        infantry.push(u.id);
    }
    world.recompute_vision();
    (world, wagon, infantry[0])
}

#[test]
fn supply_wagons_follow_a_frontline_unit_and_rejoin_after_a_loss() {
    let (mut world, wagon, leader) = expedition();
    let orders = super::decide_commands(&world, AI);
    for cmd in &orders {
        world.apply_command(AI, cmd);
    }
    assert_eq!(
        world.units[&wagon].order,
        Order::Duty(crate::Duty::Escorting(leader))
    );
    assert!(matches!(world.units[&leader].order, Order::Attack(_)));
    world.units.remove(&leader);
    for _ in 0..40 {
        world.step(&[]);
    }
    for cmd in super::decide_commands(&world, AI) {
        world.apply_command(AI, &cmd);
    }
    assert!(
        matches!(world.units[&wagon].order,Order::Duty(crate::Duty::Escorting(new)) if new!=leader)
    );
}

#[test]
fn idle_reserves_cover_a_visible_raid_before_marching_on_a_distant_city() {
    let (mut world, _, troop) = expedition();
    let rival = world.units.values_mut().find(|u| u.owner != AI).unwrap();
    rival.kind = UnitKind::Siege;
    rival.pos = crate::Vec2::from_tile(15, 8);
    let raid = rival.pos;
    world.recompute_vision();
    let orders = super::decide_commands(&world, AI);
    assert!(orders.iter().any(
        |c| matches!(c,Command::AttackMove{units,target} if *target==raid && units.contains(&troop))
    ));
    world.vision.get_mut(&AI).unwrap().decay_to_explored();
    assert!(
        super::decide_commands(&world, AI)
            .iter()
            .all(|c| !matches!(c,Command::AttackMove{target,..} if *target==raid))
    );
}

#[test]
fn conquest_prioritizes_mobilization_over_a_race_for_wonders() {
    let mut w = World::new_game(
        43,
        &[("South", Nation::Egypt), ("North", Nation::Greece)],
        Skirmish {
            opening: Opening::Industrial,
            victory: crate::sim::VictoryRule::Conquest,
            ..Skirmish::default()
        },
    );
    for _ in 0..360 * TICKS_PER_SECOND {
        let orders: Vec<_> = decide_at_difficulty(&w, AI, Difficulty::Standard)
            .into_iter()
            .map(|order| (AI, order))
            .collect();
        w.step(&orders);
        if w.factions[&AI].tech.military == crate::MAX_TECH_LEVEL {
            break;
        }
    }
    assert_eq!(w.wonder_points(AI), 0);
    assert_eq!(w.factions[&AI].tech.military, crate::MAX_TECH_LEVEL);
}

#[test]
fn an_early_metal_shortage_does_not_stall_the_river_opening() {
    use crate::sim::{Landscape, VictoryRule};
    let mut world = World::new_game(
        91,
        &[("Home", Nation::Rome), ("Opponent", Nation::Egypt)],
        Skirmish {
            landscape: Landscape::Riverlands,
            victory: VictoryRule::Conquest,
            ..Skirmish::default()
        },
    );
    for _ in 0..420 * TICKS_PER_SECOND {
        let orders = world
            .factions
            .keys()
            .flat_map(|&owner| {
                decide_at_difficulty(&world, owner, Difficulty::Standard)
                    .into_iter()
                    .map(move |cmd| (owner, cmd))
            })
            .collect::<Vec<_>>();
        world.step(&orders);
    }
    for owner in world.factions.values() {
        assert!(owner.age >= Age::Classical, "{:?}", owner);
        assert!(
            world
                .buildings
                .values()
                .any(|b| b.owner == owner.id && b.kind == BuildingKind::Mine)
        );
    }
}

fn expedition_ready_to_embark() -> (World, crate::Vec2) {
    use crate::sim::{Landscape, VictoryRule};
    let mut settings = Skirmish::new(Landscape::Archipelago, Opening::Ancient);
    settings.victory = VictoryRule::Conquest;
    let mut world = World::new_game(17, &[("A", Nation::Rome), ("B", Nation::Persia)], settings);
    let target = world
        .buildings
        .values()
        .find(|b| b.owner != AI && b.kind == BuildingKind::City)
        .unwrap()
        .center();
    for u in world.units.values_mut().filter(|u| u.owner == AI) {
        if u.kind == UnitKind::Scout {
            u.pos = target;
        } else {
            u.kind = UnitKind::Hoplite;
            u.order = Order::Idle;
        }
    }
    world.recompute_vision();
    (world, target)
}

#[test]
fn an_island_expedition_reroutes_only_after_scouts_report_a_guarded_coast() {
    let (mut world, target) = expedition_ready_to_embark();
    let sail = |world: &World| super::decide_commands(world, AI);
    let direct = sail(&world);
    assert!(
        direct
            .iter()
            .any(|cmd| matches!(cmd,Command::AttackMove{target:p,..} if p==&target))
    );
    let guard = world
        .buildings
        .values_mut()
        .find(|b| b.owner != AI && b.kind == BuildingKind::Farm)
        .unwrap();
    guard.kind = BuildingKind::Fort;
    guard.tile = (47, 47);
    let fort = guard.center();
    assert_eq!(
        world.visibility_at(AI, 47, 47),
        crate::Visibility::Unexplored
    );
    assert_eq!(sail(&world), direct);
    world
        .units
        .values_mut()
        .find(|u| u.owner == AI && u.kind == UnitKind::Scout)
        .unwrap()
        .pos = fort;
    world.recompute_vision();
    let orders = sail(&world);
    for order in &orders {
        world.apply_command(AI, order);
    }
    let army = world
        .units
        .values()
        .filter(|u| u.owner == AI && u.kind == UnitKind::Hoplite)
        .collect::<Vec<_>>();
    assert!(army.len() >= 3);
    for u in army {
        assert!(
            matches!(u.order, Order::MoveTo(p) if !p.within(fort, 7 * crate::FIXED_SCALE)),
            "expected a new approach for {u:?}"
        );
        assert!(
            world
                .queued_stops(u.id)
                .any(|p| p.within(target, 2 * crate::FIXED_SCALE))
        );
    }
}

#[test]
fn rivals_ring_the_town_bell_and_resume_work_after_a_raid() {
    use crate::ShelterOrder;
    let mut world = World::new_skirmish(17, &["Town", "Raider"]);
    let home = world
        .buildings
        .values()
        .find(|b| b.owner == AI && b.kind == BuildingKind::City)
        .unwrap();
    let city = home.id;
    let enemy = world.units.values_mut().find(|u| u.owner != AI).unwrap();
    enemy.kind = UnitKind::Cavalry;
    let (id, start) = (enemy.id, enemy.pos);
    enemy.pos = home.center();
    world.recompute_vision();
    let workers = world.town_bell_workers(city);
    assert!(workers.len() >= 3);
    let call = Command::Shelter {
        city,
        order: ShelterOrder::Enter(workers.clone()),
    };
    let orders = super::decide_commands(&world, AI);
    assert!(orders.contains(&call));
    for command in orders {
        world.apply_command(AI, &command);
    }
    assert!(workers.iter().all(
        |id| matches!(world.units[id].order, Order::Garrison {city:target,..} if target==city)
    ));
    let release = Command::Shelter {
        city,
        order: ShelterOrder::Release,
    };
    let continued = super::decide_commands(&world, AI);
    assert!(!continued.contains(&call) && !continued.contains(&release));
    world.units.get_mut(&id).unwrap().pos = start;
    world.recompute_vision();
    assert!(super::decide_commands(&world, AI).contains(&release));
    world.apply_command(AI, &release);
    assert!(
        workers
            .iter()
            .any(|id| matches!(world.units[id].order, Order::Work(_)))
    );
}

#[test]
fn a_wonder_builder_funds_a_city_project_in_time_to_compete() {
    let mut w = World::new_game(
        43,
        &[("South", Nation::Egypt), ("North", Nation::Greece)],
        Skirmish {
            opening: Opening::Industrial,
            ..Default::default()
        },
    );
    for _ in 0..600 * TICKS_PER_SECOND {
        let orders: Vec<_> = decide_at_difficulty(&w, AI, Difficulty::Standard)
            .into_iter()
            .map(|order| (AI, order))
            .collect();
        w.step(&orders);
        if w.winner.is_some() {
            break;
        }
    }
    assert!(
        w.buildings
            .values()
            .any(|b| b.owner == AI && b.wonder.is_some_and(|w| w.spec().patronage.is_some()))
    );
    assert_eq!(w.victory_method(), Some(crate::sim::Victory::Wonders));
}

#[test]
fn damaged_reserves_can_recover_without_pulling_a_patrol_from_the_field() {
    let mut w = World::new_skirmish(76, &["Home", "Opponent"]);
    let mut reserve = w.units.values_mut().filter(|u| u.owner == AI).take(3);
    let hurt = reserve.next().unwrap();
    hurt.kind = UnitKind::Hoplite;
    hurt.order = Order::Idle;
    hurt.hp = 20;
    let injured = hurt.id;
    let guard = reserve.next().unwrap();
    guard.kind = UnitKind::Hoplite;
    guard.order = Order::Duty(crate::Duty::Holding);
    guard.hp = 20;
    let well = reserve.next().unwrap();
    well.kind = UnitKind::Hoplite;
    well.order = Order::Idle;
    well.hp = well.kind.spec().max_hp;
    let orders = super::decide_commands(&w, AI);
    assert!(
        orders.contains(&Command::assign(vec![injured], crate::Maneuver::Recover)),
        "{orders:?}"
    );
}

#[test]
fn a_patron_builds_a_defensive_line_before_an_investment_with_multiple_rivals() {
    let mut world = World::new_game(
        43,
        &[
            ("Home", Nation::Egypt),
            ("North", Nation::Greece),
            ("South", Nation::Japan),
        ],
        Skirmish {
            opening: Opening::Industrial,
            ..Default::default()
        },
    );
    for _ in 0..480 * TICKS_PER_SECOND {
        let orders = super::decide_commands(&world, AI)
            .into_iter()
            .map(|order| (AI, order))
            .collect::<Vec<_>>();
        world.step(&orders);
        if world.wonder_project(AI).is_some() {
            break;
        }
    }
    assert!(world.wonder_project(AI).is_some());
    assert!(
        world
            .construction_sites(AI)
            .any(|(kind, _, _)| kind == BuildingKind::Fort)
    );
    for _ in 0..30 * TICKS_PER_SECOND {
        world.step(&[]);
    }
    assert!(world.city_count(AI) >= 3);
    assert!(
        world
            .buildings
            .values()
            .any(|b| b.owner == AI && b.kind == BuildingKind::Fort)
    );
    assert!(
        world
            .buildings
            .values()
            .any(|b| b.owner == AI && b.kind == BuildingKind::Watchtower)
    );
}

fn observed_raider(world: &mut World, tile: (i32, i32)) {
    let rival = FactionId(1);
    world.factions.get_mut(&rival).unwrap().age = Age::Information;
    let raider = world.units.values_mut().find(|u| u.owner == rival).unwrap();
    raider.kind = UnitKind::Siege;
    raider.order = Order::Idle;
    raider.pos = crate::Vec2::from_tile(tile.0, tile.1);
    world
        .vision
        .get_mut(&AI)
        .unwrap()
        .reveal_circle(&world.map, tile.0, tile.1, 1);
}

fn two_cities() -> World {
    let mut world = trade_hub();
    let builder = world
        .units
        .values()
        .find(|u| u.owner == AI && u.kind == UnitKind::Citizen)
        .unwrap()
        .id;
    world.apply_command(
        AI,
        &Command::Construct {
            builder,
            kind: BuildingKind::City,
            tile: (16, 16),
        },
    );
    for _ in 0..54 * TICKS_PER_SECOND {
        world.step(&[]);
    }
    world
}

#[test]
fn citizens_train_in_a_safer_city_when_the_first_is_under_visible_threat() {
    let mut world = two_cities();
    let cities = world
        .buildings
        .values()
        .filter(|b| b.owner == AI && b.kind == BuildingKind::City)
        .map(|b| b.id)
        .collect::<Vec<_>>();
    assert_eq!(cities.len(), 2);
    let training = |world: &World| {
        decide_at_difficulty(world, AI, Difficulty::Standard)
            .into_iter()
            .find_map(|order| {
                if let Command::Train {
                    building,
                    kind: UnitKind::Citizen,
                } = order
                {
                    Some(building)
                } else {
                    None
                }
            })
    };
    assert_eq!(training(&world), Some(cities[0]));
    observed_raider(&mut world, (2, 8));
    assert_eq!(training(&world), Some(cities[1]));
    world.vision.get_mut(&AI).unwrap().decay_to_explored();
    assert_eq!(training(&world), Some(cities[0]));
}

#[test]
fn an_exposed_deposit_is_only_avoided_while_the_threat_is_known() {
    let mut world = trade_hub();
    let worker = world
        .units
        .values_mut()
        .find(|u| u.owner == AI && u.kind == UnitKind::Citizen)
        .unwrap();
    worker.order = Order::Idle;
    let id = worker.id;
    let site = world
        .known_deposits(AI)
        .find(|n| n.pos.to_tile() == (13, 3))
        .unwrap();
    world.nodes.retain(|&key, _| key == site.id);
    let gathering = |world: &World| {
        decide_at_difficulty(world, AI, Difficulty::Standard).contains(&Command::Gather {
            units: vec![id],
            node: site.id,
        })
    };
    assert!(gathering(&world));
    observed_raider(&mut world, (18, 3));
    assert!(!gathering(&world));
    world.vision.get_mut(&AI).unwrap().decay_to_explored();
    assert!(gathering(&world));
}

#[test]
fn a_captured_province_is_no_longer_an_attack_target_during_assimilation() {
    use crate::sim::CityStatus;
    let mut world = two_cities();
    let rival = FactionId(1);
    let city = world
        .buildings
        .values_mut()
        .find(|b| b.tile == (16, 16) && b.kind == BuildingKind::City)
        .unwrap();
    city.hp = 1;
    let id = city.id;
    let troops = world
        .units
        .values_mut()
        .filter(|u| u.owner == rival && u.kind == UnitKind::Citizen)
        .map(|u| {
            u.pos = crate::Vec2::from_tile(17, 16);
            u.kind = UnitKind::Hoplite;
            u.order = Order::Idle;
            u.id
        })
        .collect();
    world.recompute_vision();
    let attacks_city = |w: &World| {
        decide_at_difficulty(w, rival, Difficulty::Veteran)
            .into_iter()
            .any(|cmd| matches!(cmd,Command::Attack{target,..} if target==id))
    };
    assert!(attacks_city(&world));
    world.step(&[(
        rival,
        Command::Attack {
            units: troops,
            target: id,
        },
    )]);
    for _ in 1..2 * TICKS_PER_SECOND {
        world.step(&[]);
    }
    assert!(
        matches!(world.visible_city_status(rival,id),Some(CityStatus::Occupied{occupier,..}) if occupier==rival)
    );
    assert!(!attacks_city(&world));
}

fn science_countdown() -> World {
    let mut world = reconnoitered_army();
    let leader = world.factions.get_mut(&AI).unwrap();
    leader.age = Age::Information;
    leader.tech.science = crate::MAX_TECH_LEVEL;
    leader.resources = crate::Resources::new(500, 500, 500, 500, 500, 500);
    let orders = [(5, 8), (8, 11)].map(|tile| {
        (
            AI,
            Command::Build {
                kind: BuildingKind::Library,
                tile,
            },
        )
    });
    world.step(&orders);
    for _ in 1..2 * TICKS_PER_SECOND {
        world.step(&[]);
    }
    assert_eq!(world.victory_bids().next().unwrap().0, AI);
    world
}

#[test]
fn a_scout_searches_a_reported_settlement_without_knowing_the_hidden_libraries() {
    let mut world = science_countdown();
    let rival = FactionId(1);
    let scout = world
        .units
        .values()
        .find(|u| u.owner == rival && u.kind == UnitKind::Scout)
        .unwrap()
        .id;
    let city = world
        .buildings
        .values()
        .find(|b| b.owner == AI && b.kind == BuildingKind::City)
        .unwrap();
    let (x, y) = city.tile;
    let center = city.center();
    let search = |w: &World| {
        decide_at_difficulty(w, rival, Difficulty::Veteran)
            .into_iter()
            .find_map(|cmd| {
                let Command::Move { units, target } = cmd else {
                    return None;
                };
                (units == [scout]).then_some(target)
            })
    };
    assert_ne!(search(&world), Some(center));
    let fog = world.vision.get_mut(&rival).unwrap();
    fog.reveal_circle(&world.map, x, y, 1);
    assert_eq!(
        world
            .known_buildings(rival)
            .filter(|b| b.owner == AI)
            .count(),
        1
    );
    let target = search(&world).unwrap();
    assert!(target.within(center, crate::sim::CITY_ECONOMIC_RADIUS));
    assert_eq!(
        world.visibility_at(rival, target.to_tile().0, target.to_tile().1),
        crate::Visibility::Unexplored
    );
    world
        .vision
        .get_mut(&rival)
        .unwrap()
        .reveal_circle(&world.map, x, y, 5);
    assert_eq!(search(&world), None);
}

#[test]
fn a_rival_can_replace_a_lost_scout_to_find_a_leaders_missing_objective() {
    let mut world = science_countdown();
    let rival = FactionId(1);
    world
        .units
        .retain(|_, u| u.owner != rival || u.kind != UnitKind::Scout);
    world.factions.get_mut(&rival).unwrap().resources =
        crate::Resources::new(500, 500, 500, 500, 500, 500);
    let barracks = world
        .buildings
        .values()
        .find(|b| b.owner == rival && b.kind == BuildingKind::Library)
        .unwrap()
        .id;
    world.buildings.get_mut(&barracks).unwrap().kind = BuildingKind::Barracks;
    let scout = Command::Train {
        building: barracks,
        kind: UnitKind::Scout,
    };
    let requests_scout =
        |w: &World| decide_at_difficulty(w, rival, Difficulty::Standard).contains(&scout);
    assert!(requests_scout(&world));
    world.apply_command(rival, &scout);
    assert!(!requests_scout(&world));
}

#[test]
fn rivals_wait_for_active_producers_before_spending_on_improvements() {
    let nations = [("Greece", Nation::Greece), ("China", Nation::China)];
    let mut world = World::new_game(17, &nations, Skirmish::default());
    let mut investments = 0;
    for _ in 0..720 * TICKS_PER_SECOND {
        let orders = world
            .factions
            .keys()
            .flat_map(|&owner| {
                super::decide_commands(&world, owner)
                    .into_iter()
                    .map(move |order| (owner, order))
            })
            .collect::<Vec<_>>();
        for (owner, order) in &orders {
            if let Command::Construct { kind, tile, .. } = *order
                && let Some(city) = world.economic_city_for(*owner, kind, tile)
                && let Some(effect) = world.projected_district(city, kind)
            {
                assert!(effect.producers > 0, "{effect:?}");
                investments += 1;
            }
        }
        world.step(&orders);
        if world.winner.is_some() {
            break;
        }
    }
    assert!(investments > 0);
}

#[test]
fn a_science_contender_places_replacement_libraries_outside_visible_danger() {
    let mut game = World::new_skirmish(221, &["Greece", "Japan"]);
    let nation = game.factions.get_mut(&AI).unwrap();
    nation.age = Age::Information;
    nation.resources = crate::Resources::new(500, 500, 500, 500, 500, 500);
    let placement = |w: &World| {
        let plan = decide_at_difficulty(w, AI, Difficulty::Standard);
        let (x, y) = plan
            .iter()
            .find_map(|order| {
                if let Command::Build {
                    kind: BuildingKind::Library,
                    tile,
                } = order
                {
                    Some(*tile)
                } else {
                    None
                }
            })
            .unwrap();
        crate::Vec2::from_tile(x, y)
    };
    let planned = placement(&game);
    let raider = (1, 8);
    observed_raider(&mut game, raider);
    let threat = game
        .units
        .values()
        .find(|u| u.owner != AI && u.kind == UnitKind::Siege)
        .unwrap();
    let exposed = |site: crate::Vec2| site.within(threat.pos, game.unit_spec(threat).range);
    assert!(exposed(planned));
    let fallback = placement(&game);
    assert!(!exposed(fallback), "{fallback:?}");
    game.vision.get_mut(&AI).unwrap().decay_to_explored();
    assert_eq!(placement(&game), planned);
}

#[test]
fn a_visible_threat_to_a_science_bid_prompts_one_affordable_spare_library() {
    let mut world = science_countdown();
    let purchase = |game: &World| {
        decide_at_difficulty(game, AI, Difficulty::Veteran)
            .into_iter()
            .find(|cmd| {
                matches!(
                    cmd,
                    Command::Build {
                        kind: BuildingKind::Library,
                        ..
                    }
                )
            })
    };
    assert_eq!(purchase(&world), None);
    observed_raider(&mut world, (1, 8));
    let mut hidden = world.clone();
    hidden.vision.get_mut(&AI).unwrap().decay_to_explored();
    assert_eq!(purchase(&hidden), None);
    let mut broke = world.clone();
    broke.factions.get_mut(&AI).unwrap().resources = crate::Resources::default();
    assert_eq!(purchase(&broke), None);
    let order = purchase(&world).unwrap();
    world.apply_command(AI, &order);
    assert_eq!(world.library_count(AI), crate::sim::SCIENCE_LIBRARIES + 1);
    let threat = world
        .units
        .values()
        .find(|u| u.owner != AI && u.kind == UnitKind::Siege)
        .unwrap();
    let library = world
        .buildings
        .values()
        .rev()
        .find(|b| b.owner == AI && b.kind == BuildingKind::Library)
        .unwrap();
    assert!(
        !library
            .center()
            .within(threat.pos, world.unit_spec(threat).range)
    );
    assert_eq!(purchase(&world), None);
}
