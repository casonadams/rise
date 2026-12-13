use super::*;
use crate::{Age, Command, Resources, TICKS_PER_SECOND, UnitKind, Vec2};

const HOME: FactionId = FactionId(0);
const EAST: FactionId = FactionId(1);

fn empire() -> World {
    let mut world = World::new_skirmish(7, &["West", "East"]);
    let state = world.factions.get_mut(&HOME).unwrap();
    state.age = Age::Industrial;
    state.tech.military = 2;
    state.tech.science = 2;
    state.resources = Resources::new(1000, 1000, 1000, 1000, 1000, 0);
    world
}

fn construct(world: &mut World, kind: BuildingKind, tile: (i32, i32)) -> Command {
    let builder = world.spawn_unit(HOME, UnitKind::Citizen, Vec2::from_tile(tile.0, tile.1));
    Command::Construct {
        builder,
        kind,
        tile,
    }
}

#[test]
fn only_a_completed_fort_projects_a_frontier_and_defends_it() {
    let mut world = empire();
    let tile = (21, 8);
    let kind = BuildingKind::Fort;
    let target = Vec2::from_tile(25, 8);
    assert_eq!(world.map.owner_at(21, 8), None);
    assert!(!world.can_place_building(HOME, BuildingKind::Watchtower, tile));
    assert!(!world.can_place_building(HOME, kind, (23, 8)));
    assert!(!world.can_place_building(HOME, kind, (38, 36)));
    assert!(world.can_place_building(HOME, kind, tile));
    world.factions.get_mut(&HOME).unwrap().tech.military = 1;
    assert!(!world.can_place_building(HOME, kind, tile));
    world.factions.get_mut(&HOME).unwrap().tech.military = 2;
    let cmd = construct(&mut world, kind, tile);
    world.step(&[(HOME, cmd)]);
    for _ in 1..kind.construction_ticks().unwrap() {
        assert_eq!(world.map.owner_at(25, 8), None);
        world.step(&[]);
    }
    assert_eq!(world.map.owner_at(25, 8), Some(HOME));
    let scout = world.spawn_unit(EAST, UnitKind::Scout, target);
    for _ in 0..5 {
        world.step(&[]);
    }
    assert_eq!(
        world.units[&scout].hp,
        UnitKind::Scout.spec().max_hp - kind.attack_spec().unwrap().damage
    );
    let fort = world
        .buildings
        .values_mut()
        .find(|b| b.kind == kind)
        .unwrap();
    fort.hp = 0;
    world.step(&[]);
    assert_eq!(world.map.owner_at(25, 8), None);
}

#[test]
fn rival_claims_at_identical_range_form_neutral_frontiers() {
    for (left, right) in [(HOME, EAST), (EAST, HOME), (HOME, HOME)] {
        let mut world = empire();
        world.spawn_building(left, BuildingKind::Fort, (20, 24));
        world.spawn_building(right, BuildingKind::Fort, (28, 24));
        world.recompute_borders();
        assert_eq!(world.map.contested_at(24, 24), left != right);
        assert_eq!(world.map.owner_at(24, 24), (left == right).then_some(left));
        assert_eq!(world.map.owner_at(23, 24), Some(left));
        assert_eq!(world.map.owner_at(25, 24), Some(right));
    }
}

#[test]
fn wells_reserve_a_single_field_and_produce_capped_oil_only_after_completion() {
    let mut world = empire();
    let kind = BuildingKind::OilWell;
    let tile = world.discovered_oil(HOME).next().unwrap();
    assert!(!world.can_place_building(HOME, kind, (2, 2)));
    world.factions.get_mut(&HOME).unwrap().age = Age::Enlightenment;
    assert!(!world.can_place_building(HOME, kind, tile));
    world.factions.get_mut(&HOME).unwrap().age = Age::Industrial;
    let other = (tile.0 + 2, tile.1);
    assert!(world.can_place_building(HOME, kind, other));
    let cmds = [tile, other].map(|pos| (HOME, construct(&mut world, kind, pos)));
    world.step(&cmds);
    assert_eq!(world.construction_sites(HOME).count(), 1);
    for _ in 1..kind.construction_ticks().unwrap() {
        world.step(&[]);
    }
    assert_eq!(world.factions[&HOME].resources.oil, 0);
    for _ in 0..30 * TICKS_PER_SECOND {
        world.step(&[]);
    }
    assert_eq!(world.factions[&HOME].resources.oil, 70);
    assert!(!world.can_place_building(HOME, kind, other));
}

#[test]
fn each_start_has_a_discoverable_field_inside_its_borders() {
    for seed in 0..32 {
        let mut world = World::new_skirmish(seed, &["a", "b", "c", "d", "e", "f", "g", "h"]);
        for state in world.factions.values_mut() {
            state.age = Age::Industrial;
            state.tech.science = 2;
        }
        for &id in world.factions.keys() {
            assert!(
                world
                    .discovered_oil(id)
                    .any(|tile| world.can_place_building(id, BuildingKind::OilWell, tile)),
                "seed {seed} {id:?}"
            );
        }
    }
}

#[test]
fn founding_a_city_requires_scouting_and_uncontested_ground() {
    let mut world = empire();
    world.factions.get_mut(&HOME).unwrap().tech.civic = 1;
    let tile = (24, 24);
    let city = BuildingKind::City;
    assert!(!world.can_place_building(HOME, city, tile));
    let scout = world.spawn_unit(HOME, UnitKind::Scout, Vec2::from_tile(24, 24));
    world.recompute_vision();
    assert!(world.can_place_building(HOME, city, tile));
    world.units.remove(&scout);
    world.recompute_vision();
    assert!(world.can_place_building(HOME, city, tile));
    world.spawn_building(HOME, BuildingKind::Fort, (20, 24));
    world.spawn_building(EAST, BuildingKind::Fort, (28, 24));
    world.recompute_borders();
    assert!(world.map.contested_at(24, 24));
    assert!(!world.can_place_building(HOME, city, tile));
}

#[test]
fn the_survey_only_counts_visible_unclaimed_ground_that_the_finished_fort_secures() {
    let mut world = empire();
    let tile = (21, 8);
    let kind = BuildingKind::Fort;
    let cmd = construct(&mut world, kind, tile);
    world.recompute_vision();
    let before = world.checksum();
    let survey = world.frontier_survey(HOME, kind, tile).unwrap();
    assert_eq!(world.checksum(), before);
    assert!(!survey.open_tiles().is_empty());
    assert!(!survey.includes((18, 8)));
    for &(x, y) in survey.open_tiles() {
        assert_eq!(world.visibility_at(HOME, x, y), Visibility::Visible);
        assert_eq!(world.map.owner_at(x, y), None);
        assert!(!world.map.contested_at(x, y));
    }
    world.step(&[(HOME, cmd)]);
    assert!(world.frontier_survey(HOME, kind, tile).is_none());
    for _ in 1..kind.construction_ticks().unwrap() {
        world.step(&[]);
    }
    for &(x, y) in survey.open_tiles() {
        assert_eq!(world.map.owner_at(x, y), Some(HOME));
    }
}

#[test]
fn the_survey_never_reveals_activity_behind_the_fog_or_counts_disputed_land() {
    let mut world = empire();
    let kind = BuildingKind::City;
    world.factions.get_mut(&HOME).unwrap().tech.civic = 1;
    let tile = (24, 21);
    let inspect = |w: &World| w.frontier_survey(HOME, kind, tile);
    assert!(inspect(&world).is_none());
    world
        .vision
        .get_mut(&HOME)
        .unwrap()
        .reveal_circle(&world.map, tile.0, tile.1, 10);
    let observed = inspect(&world).unwrap();
    assert!(observed.includes((24, 24)));
    world.recompute_vision();
    assert_eq!(
        world.visibility_at(HOME, tile.0, tile.1),
        Visibility::Explored
    );
    assert!(inspect(&world).is_none());
    for (owner, x) in [(HOME, 20), (EAST, 28)] {
        world.spawn_building(owner, BuildingKind::Fort, (x, 26));
    }
    world.recompute_borders();
    assert!(inspect(&world).is_none());
    world
        .vision
        .get_mut(&HOME)
        .unwrap()
        .reveal_circle(&world.map, tile.0, tile.1, 10);
    let known = world.frontier_survey(HOME, kind, (20, 18)).unwrap();
    assert!(world.map.contested_at(24, 24));
    assert!(!known.includes((24, 24)));
    assert!(!known.includes((25, 24)));
    assert!(
        world
            .frontier_survey(HOME, BuildingKind::Farm, (9, 11))
            .is_none()
    );
}

#[test]
fn a_free_play_survey_recalls_explored_islands_without_crossing_the_sea() {
    use crate::{
        Nation,
        sim::{Landscape, Opening},
    };
    let mut world = World::new_free_play(
        127,
        ("Home", Nation::Persia),
        Landscape::Archipelago,
        Opening::Industrial,
    );
    let kind = BuildingKind::City;
    let tile = (53, 53);
    assert!(world.frontier_survey(HOME, kind, tile).is_none());
    world
        .vision
        .get_mut(&HOME)
        .unwrap()
        .reveal_circle(&world.map, tile.0, tile.1, 30);
    world.recompute_vision();
    let survey = world.frontier_survey(HOME, kind, tile).unwrap();
    assert!(survey.first_on_island);
    assert!(survey.includes(tile));
    assert!(
        survey
            .open_tiles()
            .iter()
            .all(|&t| world.map.same_landmass(tile, t))
    );
    let minerals = world
        .discovered_oil(HOME)
        .filter(|&p| survey.includes(p))
        .count();
    assert_eq!(survey.oil, minerals);
    let cmd = construct(&mut world, kind, tile);
    world.step(&[(HOME, cmd)]);
    let other = world.frontier_survey(HOME, kind, (46, 53)).unwrap();
    assert!(!other.first_on_island);
}
