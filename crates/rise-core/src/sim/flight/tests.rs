use super::*;
use crate::{
    BuildingKind, Command, Duty, ManagementOrder, Nation, Order, Terrain, UnitKind, Visibility,
    World,
    sim::{AttritionState, DistrictSite, Event, Landscape, Opening, Skirmish, Teams},
};

const HOME: FactionId = FactionId(0);
const RIVAL: FactionId = FactionId(1);
const ALLY: FactionId = FactionId(2);
const BASE: (i32, i32) = (11, 8);
const TARGET: (i32, i32) = (28, 18);

fn fleet() -> (World, EntityId) {
    let mut settings = Skirmish::new(Landscape::Heartland, Opening::Industrial);
    settings.teams = Teams::TwoSides;
    let mut world = World::new_game(
        17,
        &[
            ("Home", Nation::Rome),
            ("West", Nation::China),
            ("Coast", Nation::Greece),
        ],
        settings,
    );
    world.factions.get_mut(&HOME).unwrap().resources.oil = 300;
    let field = world.spawn_building(HOME, BuildingKind::Airfield, BASE);
    (world, field)
}

fn plan(airfield: EntityId, service: AirService, tile: (i32, i32)) -> FlightPlan {
    FlightPlan {
        airfield,
        service,
        tile,
    }
}

fn dispatch(world: &mut World, flight: FlightPlan) -> u32 {
    let route = world.flight_route(HOME, flight).unwrap();
    world.apply_command(HOME, &Command::Manage(ManagementOrder::Dispatch(flight)));
    assert_eq!(
        world.flight(flight.airfield).unwrap().phase(world.tick),
        FlightPhase::Outbound
    );
    route.travel_ticks
}

fn travel(world: &mut World, ticks: u32) -> Vec<FlightEvent> {
    (0..ticks)
        .flat_map(|_| world.step(&[]).events)
        .filter_map(|(owner, event)| {
            if let (HOME, Event::Flight { event, .. }) = (owner, event) {
                Some(event)
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn airfields_require_a_secure_district_and_the_owners_authority() {
    let (mut world, field) = fleet();
    let city = world.buildings[&field].district_center().unwrap();
    assert_eq!(
        world.district_site(HOME, BuildingKind::Airfield, (8, 10)),
        DistrictSite::Reserved(city)
    );
    for owner in [RIVAL, ALLY] {
        assert_eq!(
            world.flight_offer(owner, field, AirService::Survey),
            Err(FlightBlock::Unavailable)
        );
    }
    assert_eq!(
        world.flight_offer(HOME, city, AirService::Survey),
        Err(FlightBlock::Unavailable)
    );
    world.breach_city(city);
    assert_eq!(
        world.flight_offer(HOME, field, AirService::Survey),
        Err(FlightBlock::Disconnected)
    );
}

#[test]
fn illegal_flights_cannot_spend_or_leak_unseen_terrain() {
    let (mut world, field) = fleet();
    let index = world.map.index(11, 10).unwrap();
    world.map.tiles[index] = Terrain::Water;
    for (service, tile, reason) in [
        (
            AirService::Survey,
            (i32::MAX, i32::MAX),
            FlightBlock::OutsideMap,
        ),
        (AirService::Survey, (-1, 2), FlightBlock::OutsideMap),
        (AirService::Survey, (38, 8), FlightBlock::OutOfRange),
        (AirService::Relief, (11, 10), FlightBlock::NeedLand),
        (AirService::Relief, TARGET, FlightBlock::Unseen),
        (AirService::Airlift, (8, 8), FlightBlock::NoReserves),
    ] {
        let order = plan(field, service, tile);
        assert_eq!(world.flight_route(HOME, order), Err(reason));
        let before = world.checksum();
        world.apply_command(HOME, &Command::Manage(ManagementOrder::Dispatch(order)));
        assert_eq!(world.checksum(), before);
    }
    let limit = plan(field, AirService::Survey, (37, 8));
    assert!(world.flight_route(HOME, limit).is_ok());
    world.factions.get_mut(&HOME).unwrap().resources.oil = 19;
    assert_eq!(
        world.flight_route(HOME, limit),
        Err(FlightBlock::InsufficientResources)
    );
}

#[test]
fn survey_reveals_the_route_and_target_only_to_its_side_then_leaves_memory() {
    let (mut world, field) = fleet();
    let order = plan(field, AirService::Survey, TARGET);
    let sight = |world: &World, owner| world.visibility_at(owner, TARGET.0, TARGET.1);
    assert_eq!(sight(&world, HOME), Visibility::Unexplored);
    let ticks = dispatch(&mut world, order);
    assert_eq!(world.flight_route(HOME, order), Err(FlightBlock::Busy));
    world.apply_command(HOME, &Command::Manage(ManagementOrder::Dispatch(order)));
    assert_eq!(world.factions[&HOME].resources.oil, 280);
    assert_eq!(travel(&mut world, ticks + 4), [FlightEvent::Surveying]);
    for owner in [HOME, ALLY] {
        assert_eq!(sight(&world, owner), Visibility::Visible);
        assert_eq!(
            world.visibility_at(owner, TARGET.0 + SURVEY_RADIUS, TARGET.1),
            Visibility::Visible
        );
    }
    assert_eq!(sight(&world, RIVAL), Visibility::Unexplored);
    let flight = world.flight(field).unwrap();
    assert_eq!(
        flight.position(world.tick),
        Some(Vec2::from_tile(TARGET.0, TARGET.1))
    );
    let rest = flight.remaining(world.tick);
    travel(&mut world, rest - 1);
    assert_eq!(sight(&world, HOME), Visibility::Explored);
    assert_eq!(
        world.flight(field).unwrap().phase(world.tick),
        FlightPhase::Refueling
    );
    assert_eq!(world.flight_route(HOME, order), Err(FlightBlock::Busy));
    world.step(&[]);
    assert!(world.flight(field).is_none());
    assert!(world.flight_route(HOME, order).is_ok());
}

#[test]
fn overlapping_drops_protect_and_heal_allies_once_per_second_then_expire() {
    let (mut world, field) = fleet();
    world.spawn_building(HOME, BuildingKind::City, (19, 8));
    let second = world.spawn_building(HOME, BuildingKind::Airfield, (17, 8));
    let tile = (14, 8);
    let u = world.spawn_unit(ALLY, UnitKind::Hoplite, Vec2::from_tile(tile.0, tile.1));
    let hp = world.unit_spec(&world.units[&u]).max_hp - 10;
    world.units.get_mut(&u).unwrap().hp = hp;
    let index = world.map.index(tile.0, tile.1).unwrap();
    world.map.tiles[index] = Terrain::Grass;
    world.map.owners[index] = Some(RIVAL);
    world.allegiance_complete.insert(RIVAL);
    world.recompute_vision();
    let status = |w: &World| w.attrition_field().status(&w.units[&u]);
    assert_eq!(status(&world), AttritionState::Exposed);
    let ticks = dispatch(&mut world, plan(field, AirService::Relief, tile));
    dispatch(&mut world, plan(second, AirService::Relief, tile));
    assert_eq!(
        travel(&mut world, ticks),
        vec![FlightEvent::SuppliesLanded; 2]
    );
    assert_eq!(status(&world), AttritionState::Supplied);
    travel(&mut world, TICKS_PER_SECOND);
    assert_eq!(world.units[&u].hp, hp + RELIEF_HEAL);
    let remaining = world.flight(field).unwrap().relief_ticks(world.tick);
    travel(&mut world, remaining - 1);
    assert_eq!(world.units[&u].hp, hp + 10);
    travel(&mut world, 1);
    assert_eq!(status(&world), AttritionState::Exposed);
}

#[test]
fn airlift_reserves_population_and_restores_units_and_identity_after_save() {
    let (mut world, field) = fleet();
    let fort = world.spawn_building(ALLY, BuildingKind::Fort, TARGET);
    let origin = world.buildings[&field].center();
    let escort = world.spawn_unit(HOME, UnitKind::Hoplite, origin);
    world.units.get_mut(&escort).unwrap().order = Order::MoveTo(Vec2::from_tile(3, 3));
    let ids: Vec<_> = (0..=AIRLIFT_CAPACITY)
        .map(|_| world.spawn_unit(HOME, UnitKind::Slinger, origin))
        .collect();
    world.units.get_mut(&ids[0]).unwrap().order = Order::Duty(Duty::Holding);
    let party = &ids[..AIRLIFT_CAPACITY];
    let population = world.population_used(HOME);
    let order = plan(field, AirService::Airlift, (TARGET.0 - 1, TARGET.1));
    assert_eq!(
        world.flight_route(HOME, order).unwrap().destination,
        world.buildings[&fort].center()
    );
    let ticks = dispatch(&mut world, order);
    assert_eq!(world.population_used(HOME), population);
    assert!(party.iter().all(|id| !world.units.contains_key(id)));
    assert!(world.units.contains_key(&escort) && world.units.contains_key(&ids[AIRLIFT_CAPACITY]));
    let mut restored: World =
        postcard::from_bytes(&postcard::to_allocvec(&world).unwrap()).unwrap();
    assert_eq!(
        travel(&mut world, ticks),
        [FlightEvent::Deployed(party.to_vec())]
    );
    travel(&mut restored, ticks);
    assert_eq!(restored.checksum(), world.checksum());
    let places: std::collections::BTreeSet<_> = party
        .iter()
        .map(|id| world.units[id].pos.to_tile())
        .collect();
    assert_eq!(places.len(), AIRLIFT_CAPACITY);
    assert!(!places.contains(&TARGET));
    assert_eq!(world.population_used(HOME), population);
}

#[test]
fn transports_return_their_passengers_if_the_landing_site_is_lost() {
    let (mut world, field) = fleet();
    let origin = world.buildings[&field].center();
    let reserve = world.spawn_unit(HOME, UnitKind::SupplyWagon, origin);
    let fort = world.spawn_building(RIVAL, BuildingKind::Fort, TARGET);
    let order = plan(field, AirService::Airlift, TARGET);
    assert_eq!(
        world.flight_route(HOME, order),
        Err(FlightBlock::NoLandingSite)
    );
    world.buildings.get_mut(&fort).unwrap().owner = ALLY;
    let ticks = dispatch(&mut world, order);
    world.buildings.remove(&fort);
    world.buildings.remove(&field);
    assert!(travel(&mut world, ticks).is_empty());
    assert!(!world.units.contains_key(&reserve));
    assert_eq!(
        travel(&mut world, ticks),
        [FlightEvent::Returned(vec![reserve])]
    );
    assert!(world.units[&reserve].pos.within(origin, 3 * FIXED_SCALE));
}

fn ai_plan(world: &World) -> Option<FlightPlan> {
    crate::ai::decide_commands(world, HOME)
        .into_iter()
        .find_map(|cmd| {
            if let Command::Manage(ManagementOrder::Dispatch(order)) = cmd {
                Some(order)
            } else {
                None
            }
        })
}

#[test]
fn planners_prioritize_a_threatened_outpost_then_relief_then_survey() {
    let (mut world, field) = fleet();
    let initial = ai_plan(&world).unwrap();
    assert_eq!(initial.service, AirService::Survey);
    assert_eq!(
        world.visibility_at(HOME, initial.tile.0, initial.tile.1),
        Visibility::Unexplored
    );
    let origin = world.buildings[&field].center();
    for _ in 0..3 {
        let guard = world.spawn_unit(HOME, UnitKind::Hoplite, origin);
        world.units.get_mut(&guard).unwrap().hp -= 20;
    }
    assert_eq!(ai_plan(&world), Some(plan(field, AirService::Relief, BASE)));
    let away = Vec2::from_tile(TARGET.0, TARGET.1);
    world.spawn_building(HOME, BuildingKind::Fort, TARGET);
    world.spawn_unit(RIVAL, UnitKind::Cavalry, away);
    let idx = world.map.index(TARGET.0, TARGET.1).unwrap();
    world.map.owners[idx] = Some(HOME);
    assert_eq!(ai_plan(&world), Some(plan(field, AirService::Relief, BASE)));
    world.recompute_vision();
    assert_eq!(
        ai_plan(&world),
        Some(plan(field, AirService::Airlift, TARGET))
    );
    world.factions.get_mut(&HOME).unwrap().resources.oil = 0;
    assert!(ai_plan(&world).is_none());
}
