use super::*;
use crate::{
    Age, Command, ResourceKind, Resources, TICKS_PER_SECOND, UnitKind, Vec2, sim::CityStatus,
};

const OWNER: FactionId = FactionId(0);
const RIVAL: FactionId = FactionId(1);
const GRANARY: BuildingKind = BuildingKind::Granary;
const SITE: (i32, i32) = (8, 11);
const HALF_MINUTE: u32 = 30 * TICKS_PER_SECOND;

fn fixture() -> World {
    let mut world = World::new_skirmish(7, &["West", "East"]);
    let faction = world.factions.get_mut(&OWNER).unwrap();
    faction.age = Age::Classical;
    faction.tech.science = 1;
    faction.resources = Resources::new(2000, 2000, 2000, 2000, 2000, 0);
    world
}

fn elapse(world: &mut World, ticks: u32) {
    for _ in 0..ticks {
        world.step(&[]);
    }
}

fn build(world: &mut World, kind: BuildingKind, tile: (i32, i32)) -> Command {
    let builder = world.spawn_unit(OWNER, UnitKind::Citizen, Vec2::from_tile(tile.0, tile.1));
    Command::Construct {
        builder,
        kind,
        tile,
    }
}

fn food(world: &mut World) -> i32 {
    let before = world.factions[&OWNER].resources.food;
    elapse(world, HALF_MINUTE);
    let paid = world.factions[&OWNER].resources.food - before;
    assert_eq!(
        paid,
        world.commerce_income(OWNER)[ResourceKind::Food as usize].earned
    );
    paid
}

#[test]
fn granaries_need_science_age_radius_and_a_citizen() {
    for (age, science, tile) in [
        (Age::Ancient, 1, SITE),
        (Age::Classical, 0, SITE),
        (Age::Classical, 1, (8, 15)),
    ] {
        let mut world = fixture();
        let faction = world.factions.get_mut(&OWNER).unwrap();
        faction.age = age;
        faction.tech.science = science;
        let before = faction.resources;
        let order = build(&mut world, GRANARY, tile);
        assert!(!world.can_place_building(OWNER, GRANARY, tile));
        world.step(&[(OWNER, order)]);
        assert_eq!(before, world.factions[&OWNER].resources);
        assert_eq!(world.construction_sites(OWNER).count(), 0);
    }
    let mut world = fixture();
    assert!(world.can_place_building(OWNER, GRANARY, (8, 14)));
    world.step(&[(
        OWNER,
        Command::Build {
            kind: GRANARY,
            tile: SITE,
        },
    )]);
    assert!(!world.buildings.values().any(|b| b.kind == GRANARY));
}

#[test]
fn reservation_cost_and_completion_are_per_city() {
    let mut world = fixture();
    let home = world.capitals[&OWNER];
    let other = world.spawn_building(OWNER, BuildingKind::City, (16, 8));
    world.recompute_borders();
    let commands = [SITE, (11, 8), (16, 11)].map(|tile| (OWNER, build(&mut world, GRANARY, tile)));
    let before = world.factions[&OWNER].resources.timber;
    world.step(&commands);
    assert_eq!(world.construction_sites(OWNER).count(), 2);
    assert_eq!(
        world.factions[&OWNER].resources.timber,
        before - 2 * GRANARY.spec().cost.timber
    );
    assert_eq!(
        world.district_site(OWNER, GRANARY, (11, 8)),
        DistrictSite::Reserved(home)
    );
    assert_eq!(
        world.district_site(OWNER, GRANARY, (16, 11)),
        DistrictSite::Reserved(other)
    );
    let farm = world
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::Farm)
        .unwrap()
        .id;
    assert!(!world.district_effect(farm).unwrap().active);
    elapse(&mut world, 12 * TICKS_PER_SECOND - 1);
    assert!(world.district_effect(farm).unwrap().active);
    assert_eq!(
        world
            .buildings
            .values()
            .filter(|b| b.kind == GRANARY)
            .count(),
        2
    );
    assert!(!world.can_place_building(OWNER, GRANARY, (11, 8)));
}

#[test]
fn only_staffed_farms_in_the_linked_city_gain_food() {
    let mut world = fixture();
    world.spawn_building(OWNER, BuildingKind::City, (17, 8));
    for tile in [(17, 11), (8, 16)] {
        let farm = world.spawn_building(OWNER, BuildingKind::Farm, tile);
        world.spawn_starting_worker(OWNER, farm, tile);
    }
    let granary = world.spawn_building(OWNER, GRANARY, (17, 5));
    assert_eq!(world.district_effect(granary).unwrap().producers, 1);
    let worker = world
        .units
        .values()
        .find(|u| u.owner == OWNER && u.kind == UnitKind::Citizen)
        .unwrap()
        .id;
    world.units.get_mut(&worker).unwrap().order = Order::Idle;
    assert_eq!(food(&mut world), 65);
    world.buildings.get_mut(&granary).unwrap().hp = 0;
    assert_eq!(food(&mut world), 60);
    assert!(world.can_place_building(OWNER, GRANARY, (15, 8)));
}

#[test]
fn gathering_a_wild_food_deposit_ignores_the_local_granary() {
    let mut w = fixture();
    w.units.retain(|_, u| u.owner != OWNER);
    let node = w
        .nodes
        .values()
        .find(|n| n.kind == ResourceKind::Food)
        .unwrap()
        .clone();
    let worker = w.spawn_unit(OWNER, UnitKind::Citizen, node.pos);
    w.step(&[(
        OWNER,
        Command::Gather {
            units: vec![worker],
            node: node.id,
        },
    )]);
    let mut improved = w.clone();
    improved.spawn_building(OWNER, GRANARY, SITE);
    elapse(&mut w, HALF_MINUTE);
    elapse(&mut improved, HALF_MINUTE);
    assert!(w.nodes[&node.id].remaining < node.remaining);
    assert_eq!(
        w.factions[&OWNER].resources.food,
        improved.factions[&OWNER].resources.food
    );
}

#[test]
fn improved_farms_use_the_same_rolling_cap_and_never_raise_city_or_gather_rates() {
    let mut world = fixture();
    world.spawn_building(OWNER, GRANARY, SITE);
    assert_eq!(food(&mut world), 55);
    for tile in [(5, 8), (11, 8)] {
        let farm = world.spawn_building(OWNER, BuildingKind::Farm, tile);
        world.spawn_starting_worker(OWNER, farm, tile);
    }
    assert_eq!(food(&mut world), 70);
    assert!(world.commerce_income(OWNER)[0].capped);
    world.factions.get_mut(&OWNER).unwrap().tech.commerce = 2;
    assert_eq!(food(&mut world), 119);
}

#[test]
fn overlapping_cities_do_not_inherit_links_during_occupation_or_assimilation() {
    let mut world = fixture();
    let home = world.capitals[&OWNER];
    let other = world.spawn_building(OWNER, BuildingKind::City, (16, 8));
    let farm = world.spawn_building(OWNER, BuildingKind::Farm, (12, 10));
    let granary = world.spawn_building(OWNER, GRANARY, (12, 8));
    world.spawn_building(OWNER, GRANARY, (16, 11));
    assert_eq!(world.district_effect(farm).unwrap().city, Some(home));
    assert_eq!(world.district_effect(granary).unwrap().city, Some(home));
    world.breach_city(home);
    assert!(!world.district_effect(farm).unwrap().active);
    assert_eq!(
        world.district_site(OWNER, GRANARY, (12, 8)),
        DistrictSite::Reserved(other)
    );
    let pos = world.buildings[&home].center();
    let invader = world.spawn_unit(RIVAL, UnitKind::Hoplite, pos);
    world.step(&[]);
    assert!(matches!(
        world.city_status(home),
        Some(CityStatus::Occupied { .. })
    ));
    assert!(!world.district_effect(granary).unwrap().active);
    let mut recaptured = world.clone();
    recaptured.units.remove(&invader);
    recaptured.spawn_unit(OWNER, UnitKind::Hoplite, pos);
    recaptured.step(&[]);
    assert!(recaptured.district_effect(farm).unwrap().active);
    recaptured.buildings.get_mut(&granary).unwrap().owner = RIVAL;
    assert!(!recaptured.district_effect(farm).unwrap().active);
    world.units.remove(&invader);
    elapse(&mut world, 120 * TICKS_PER_SECOND);
    assert_eq!(world.buildings[&home].owner, RIVAL);
    assert!(!world.district_effect(farm).unwrap().active);
    assert!(!world.district_effect(granary).unwrap().active);
    assert_eq!(food(&mut world), 40);
}

#[test]
fn each_improvement_has_its_own_slot_and_uplifts_only_its_industry() {
    let mut world = fixture();
    let orders = [
        (BuildingKind::Granary, SITE),
        (BuildingKind::LumberMill, (11, 8)),
        (BuildingKind::Smelter, (5, 8)),
    ];
    assert!(!world.can_place_building(OWNER, BuildingKind::Smelter, (5, 8)));
    let owner = world.factions.get_mut(&OWNER).unwrap();
    owner.age = Age::Medieval;
    owner.tech.science = 2;
    owner.tech.commerce = 6;
    world.spawn_building(OWNER, BuildingKind::Mine, (8, 3));
    let commands = orders.map(|(kind, tile)| (OWNER, build(&mut world, kind, tile)));
    world.step(&commands);
    assert_eq!(world.construction_sites(OWNER).count(), 3);
    elapse(&mut world, HALF_MINUTE - 1);
    let before = world.factions[&OWNER].resources;
    elapse(&mut world, HALF_MINUTE);
    let bank = world.factions[&OWNER].resources;
    assert_eq!(bank.timber - before.timber, 88);
    assert_eq!(bank.metal - before.metal, 390);
    assert_eq!(bank.food - before.food, 121);
    for (kind, _) in orders {
        assert!(!world.can_place_building(OWNER, kind, (10, 10)));
        let id = world
            .buildings
            .values()
            .find(|b| b.kind == kind)
            .unwrap()
            .id;
        assert!(world.district_effect(id).unwrap().active);
    }
}

#[test]
fn a_builder_order_cannot_redirect_a_claim_to_a_new_nearer_city() {
    let mut world = fixture();
    let home = world.capitals[&OWNER];
    let tile = (12, 8);
    let order = build(&mut world, GRANARY, tile);
    world.step(&[(OWNER, order)]);
    let newer = world.spawn_building(OWNER, BuildingKind::City, (14, 8));
    elapse(&mut world, HALF_MINUTE);
    let granary = world
        .buildings
        .values()
        .find(|b| b.kind == GRANARY)
        .unwrap()
        .id;
    assert_eq!(world.district_effect(granary).unwrap().city, Some(home));
    assert_eq!(
        world.district_site(OWNER, GRANARY, (14, 10)),
        DistrictSite::Available(newer)
    );
}

#[test]
fn projections_show_gross_output_after_national_bonuses_before_the_cap() {
    let mut w = fixture();
    let city = w.capitals[&OWNER];
    w.factions.get_mut(&OWNER).unwrap().nation = crate::Nation::Egypt;
    let snapshot = w.checksum();
    let food = w.projected_district(city, GRANARY).unwrap();
    assert_eq!(
        food.output,
        DistrictOutput {
            kind: ResourceKind::Food,
            baseline: 39,
            enhanced: 57
        }
    );
    assert_eq!(w.checksum(), snapshot);
    w.factions.get_mut(&OWNER).unwrap().tech.commerce = 2;
    w.spawn_building(OWNER, BuildingKind::Mine, (10, 10));
    let metal = w.projected_district(city, BuildingKind::Smelter).unwrap();
    assert_eq!(
        metal.output,
        DistrictOutput {
            kind: ResourceKind::Metal,
            baseline: 150,
            enhanced: 240
        }
    );
    let smelter = w.spawn_building(OWNER, BuildingKind::Smelter, (10, 12));
    assert!(w.district_effect(smelter).unwrap().active);
    elapse(&mut w, HALF_MINUTE);
    let credited = w.commerce_income(OWNER)[ResourceKind::Metal as usize];
    assert_eq!(Some(credited.earned), credited.limit);
    assert!(credited.earned < metal.output.enhanced);
}
