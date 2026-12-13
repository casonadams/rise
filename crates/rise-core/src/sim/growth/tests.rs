use super::*;
use crate::{Age, Command, FactionId, Resources, UnitKind, Vec2};

const OWNER: FactionId = FactionId(0);

fn home() -> (World, EntityId) {
    let mut w = World::new_skirmish(7, &["Home", "Rival"]);
    let city = w.capitals[&OWNER];
    let f = w.factions.get_mut(&OWNER).unwrap();
    f.age = Age::Classical;
    f.tech.science = 1;
    f.resources = Resources::new(2000, 2000, 2000, 2000, 2000, 0);
    (w, city)
}

#[test]
fn varied_local_infrastructure_increases_capacity_and_claim_until_a_site_is_lost() {
    use BuildingKind::{Barracks, Farm, Mine};
    let (mut w, city) = home();
    let (x, y) = w.buildings[&city].tile;
    let fringe = (
        x + w.factions[&OWNER].claim_radius(BuildingKind::City) + 1,
        y,
    );
    let start = w.population_cap(OWNER);
    assert_eq!(w.city_development(city).unwrap().variety(), 3);
    assert_eq!(w.map.owner_at(fringe.0, fringe.1), None);
    for (kind, tile, n) in [
        (Farm, (x + 3, y), 3),
        (Barracks, (x - 3, y), 4),
        (Mine, (x, y + 3), 5),
    ] {
        let before = w.city_development(city).unwrap();
        assert_eq!(
            before.advances_with(kind),
            (n == 5).then_some(CityTier::City)
        );
        assert!(w.can_place_building(OWNER, kind, tile));
        w.apply_command(OWNER, &Command::Build { kind, tile });
        assert_eq!(w.city_development(city).unwrap().variety(), n);
    }
    assert_eq!(w.city_development(city).unwrap().tier(), CityTier::City);
    assert_eq!(w.map.owner_at(fringe.0, fringe.1), Some(OWNER));
    assert_eq!(w.population_cap(OWNER), start + Barracks.spec().pop_cap + 4);
    w.buildings
        .values_mut()
        .find(|b| b.owner == OWNER && b.kind == Mine)
        .unwrap()
        .hp = 0;
    w.step(&[]);
    assert_eq!(w.city_development(city).unwrap().tier(), CityTier::Town);
    assert_eq!(w.population_cap(OWNER), start + Barracks.spec().pop_cap);
    assert_eq!(w.map.owner_at(fringe.0, fringe.1), None);
}

#[test]
fn only_finished_buildings_contribute_to_a_metropolis() {
    use BuildingKind::{Barracks, Granary, Market, Mine, Stable};
    let (mut w, city) = home();
    let (x, y) = w.buildings[&city].tile;
    for (kind, dx, dy) in [
        (Mine, 3, 0),
        (Barracks, -3, 0),
        (Stable, 0, 3),
        (Market, 5, 0),
    ] {
        w.spawn_building(OWNER, kind, (x + dx, y + dy));
    }
    w.recompute_borders();
    let tile = (x, y + 5);
    let builder = w.spawn_unit(OWNER, UnitKind::Citizen, Vec2::from_tile(tile.0, tile.1));
    let cap = w.population_cap(OWNER);
    let radius = w.factions[&OWNER].claim_radius(BuildingKind::City) + 2;
    w.apply_command(
        OWNER,
        &Command::Construct {
            builder,
            kind: Granary,
            tile,
        },
    );
    assert_eq!(w.city_development(city).unwrap().variety(), 7);
    assert_eq!(w.map.owner_at(x + radius, y), None);
    for _ in 0..Granary.construction_ticks().unwrap() {
        w.step(&[]);
    }
    assert_eq!(
        w.city_development(city).unwrap().tier(),
        CityTier::Metropolis
    );
    assert_eq!(w.population_cap(OWNER), cap + 4);
    assert_eq!(w.map.owner_at(x + radius, y), Some(OWNER));
    w.breach_city(city);
    assert!(w.city_development(city).is_none());
    assert!(w.population_cap(OWNER) < cap);
}

#[test]
fn development_does_not_jump_to_a_newer_city_or_follow_an_enemy_takeover() {
    let (mut w, city) = home();
    let (x, y) = w.buildings[&city].tile;
    w.spawn_building(OWNER, BuildingKind::Granary, (x + 5, y));
    w.spawn_building(OWNER, BuildingKind::Stable, (x, y + 7));
    let other = w.spawn_building(OWNER, BuildingKind::City, (x + 7, y));
    w.spawn_building(OWNER, BuildingKind::Library, (x + 7, y + 2));
    let first = w.city_development(city).unwrap();
    assert!(first.includes(BuildingKind::Granary));
    assert!(!first.includes(BuildingKind::Stable));
    assert_eq!(w.city_development(other).unwrap().variety(), 1);
    w.buildings.get_mut(&city).unwrap().owner = FactionId(1);
    assert_eq!(w.city_development(city).unwrap().variety(), 0);
    assert_eq!(w.city_development(other).unwrap().variety(), 1);
}
