use super::*;

const OWNER: FactionId = FactionId(0);
const PRODUCERS: [(BuildingKind, u8, &[UnitKind], UnitKind); 2] = [
    (
        BuildingKind::Stable,
        1,
        &[UnitKind::Cavalry],
        UnitKind::Siege,
    ),
    (
        BuildingKind::SiegeFactory,
        2,
        &[UnitKind::Siege, UnitKind::SupplyWagon],
        UnitKind::Cavalry,
    ),
];

fn production_site(kind: BuildingKind, level: u8) -> (World, (i32, i32)) {
    let mut world = World::new_skirmish(99, &["Rome", "Carthage"]);
    let faction = world.factions.get_mut(&OWNER).unwrap();
    faction.resources = Resources::new(5000, 5000, 5000, 5000, 5000, 0);
    faction.age = Age::Classical;
    faction.tech.military = level;
    let tile = (0..world.map.height)
        .flat_map(|y| (0..world.map.width).map(move |x| (x, y)))
        .find(|&tile| world.can_place_building(OWNER, kind, tile))
        .unwrap();
    (world, tile)
}

fn assert_training_rejected(world: &mut World, building: EntityId, kind: UnitKind) {
    let bank = world.factions[&OWNER].resources;
    world.apply_command(OWNER, &Command::Train { building, kind });
    assert_eq!(world.factions[&OWNER].resources, bank);
    assert!(world.buildings[&building].queue.is_empty());
}

#[test]
fn classical_buildings_require_both_age_and_military_level() {
    for (kind, level, units, _) in PRODUCERS {
        for (age, military) in [(Age::Ancient, level), (Age::Classical, level - 1)] {
            let (mut world, tile) = production_site(kind, level);
            let faction = world.factions.get_mut(&OWNER).unwrap();
            faction.age = age;
            faction.tech.military = military;
            let bank = faction.resources;
            world.apply_command(OWNER, &Command::Build { kind, tile });
            assert_eq!(world.factions[&OWNER].resources, bank);
            assert!(
                !world
                    .buildings
                    .values()
                    .any(|b| b.owner == OWNER && b.kind == kind)
            );
            let producer = world.spawn_building(OWNER, kind, tile);
            assert_training_rejected(&mut world, producer, units[0]);
        }
    }
}

#[test]
fn classical_buildings_spawn_their_own_units_only() {
    for (kind, level, units, wrong) in PRODUCERS {
        let (mut world, tile) = production_site(kind, level);
        world.step(&[(OWNER, Command::Build { kind, tile })]);
        let building = world
            .buildings
            .values()
            .find(|b| b.owner == OWNER && b.kind == kind)
            .unwrap()
            .id;
        assert_training_rejected(&mut world, building, wrong);
        for &kind in units {
            world.step(&[(OWNER, Command::Train { building, kind })]);
            for _ in 0..kind.spec().train_ticks + 2 {
                world.step(&[]);
            }
            assert!(
                world
                    .units
                    .values()
                    .any(|u| u.owner == OWNER && u.kind == kind)
            );
        }
    }
}

#[test]
fn barracks_rejects_classical_producer_units_without_spending() {
    let (mut world, tile) = production_site(BuildingKind::Barracks, 2);
    let barracks = world.spawn_building(OWNER, BuildingKind::Barracks, tile);
    for kind in [UnitKind::Cavalry, UnitKind::Siege, UnitKind::SupplyWagon] {
        assert_training_rejected(&mut world, barracks, kind);
    }
}
