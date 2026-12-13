use super::defense::ATTRITION_DAMAGE;
use super::*;
use crate::ResearchOrder;

fn allegiance_order(tower: EntityId) -> Command {
    Command::Research(ResearchOrder::Allegiance { tower })
}

fn stationary(world: &mut World, owner: FactionId, kind: UnitKind, tile: (i32, i32)) -> EntityId {
    let id = world.spawn_unit(owner, kind, Vec2::from_tile(tile.0, tile.1));
    world.units.get_mut(&id).unwrap().order = Order::Construct;
    id
}

#[test]
fn citizen_constructs_tower_only_in_friendly_territory_and_it_fires_after_completion() {
    let mut world = World::new_skirmish(7, &["Rome", "Egypt"]);
    let owner = FactionId(0);
    world.factions.get_mut(&owner).unwrap().resources =
        Resources::new(1000, 1000, 1000, 1000, 1000, 1000);
    let tile = (0..world.map.height)
        .flat_map(|y| (0..world.map.width).map(move |x| (x, y)))
        .find(|&tile| world.can_place_building(owner, BuildingKind::Watchtower, tile))
        .unwrap();
    let builder = stationary(&mut world, owner, UnitKind::Citizen, tile);
    let scout = stationary(&mut world, FactionId(1), UnitKind::Scout, tile);
    let hp = world.units[&scout].hp;
    let enemy_tile = world
        .buildings
        .values()
        .find(|b| b.owner == FactionId(1) && b.kind == BuildingKind::City)
        .unwrap()
        .tile;
    assert!(!world.can_start_construction(owner, builder, BuildingKind::Watchtower, enemy_tile));
    world.step(&[(
        owner,
        Command::Build {
            kind: BuildingKind::Watchtower,
            tile,
        },
    )]);
    assert!(
        !world
            .buildings
            .values()
            .any(|b| b.kind == BuildingKind::Watchtower)
    );
    world.step(&[(
        owner,
        Command::Construct {
            builder,
            kind: BuildingKind::Watchtower,
            tile,
        },
    )]);
    for _ in 1..14 * TICKS_PER_SECOND {
        assert_eq!(world.units[&scout].hp, hp);
        world.step(&[]);
    }
    assert!(
        world
            .buildings
            .values()
            .any(|b| b.kind == BuildingKind::Watchtower)
    );
    assert_eq!(world.units[&scout].hp, hp);
    world
        .vision
        .get_mut(&owner)
        .unwrap()
        .reveal_circle(&world.map, tile.0, tile.1, 1);
    world.step(&[]);
    assert_eq!(
        world.units[&scout].hp,
        hp - BuildingKind::Watchtower.attack_spec().unwrap().damage
    );
}

#[test]
fn towers_choose_visible_nearest_living_targets_once_per_cooldown() {
    let mut world = World::new_skirmish(7, &["Rome", "Egypt"]);
    let owner = FactionId(0);
    let tile = (20, 20);
    world.units.clear();
    let tower = world.spawn_building(owner, BuildingKind::Watchtower, tile);
    let worker = stationary(&mut world, FactionId(1), UnitKind::Citizen, tile);
    let hidden = stationary(&mut world, FactionId(1), UnitKind::Scout, (21, 20));
    let near = stationary(&mut world, FactionId(1), UnitKind::Hoplite, (20, 22));
    let tied = stationary(&mut world, FactionId(1), UnitKind::Scout, (18, 20));
    world.vision.get_mut(&owner).unwrap().decay_to_explored();
    world
        .vision
        .get_mut(&owner)
        .unwrap()
        .reveal_circle(&world.map, 20, 22, 0);
    world
        .vision
        .get_mut(&owner)
        .unwrap()
        .reveal_circle(&world.map, 18, 20, 0);
    let spec = BuildingKind::Watchtower.attack_spec().unwrap();
    let before = world.units[&near].hp;
    world.step(&[]);
    assert_eq!(world.units[&near].hp, before - spec.damage);
    assert_eq!(world.units[&worker].hp, UnitKind::Citizen.spec().max_hp);
    assert_eq!(world.units[&hidden].hp, UnitKind::Scout.spec().max_hp);
    assert_eq!(world.units[&tied].hp, UnitKind::Scout.spec().max_hp);
    world.units.get_mut(&near).unwrap().hp = 0;
    for _ in 1..spec.cooldown_ticks {
        world.step(&[]);
    }
    assert_eq!(world.units[&tied].hp, UnitKind::Scout.spec().max_hp);
    // Keep the scout visible but prevent the periodic vision refresh from revealing the closer one.
    world.vision.get_mut(&owner).unwrap().decay_to_explored();
    world
        .vision
        .get_mut(&owner)
        .unwrap()
        .reveal_circle(&world.map, 18, 20, 0);
    world.step(&[]);
    assert_eq!(
        world.units[&tied].hp,
        UnitKind::Scout.spec().max_hp - spec.damage
    );
    world.buildings.get_mut(&tower).unwrap().hp = 0;
    for _ in 0..spec.cooldown_ticks {
        world.step(&[]);
    }
    assert_eq!(
        world.units[&tied].hp,
        UnitKind::Scout.spec().max_hp - spec.damage
    );
}

#[test]
fn catapult_can_damage_a_watchtower_from_outside_its_range() {
    let mut world = World::new_skirmish(7, &["Rome", "Egypt"]);
    let (owner, invader) = (FactionId(0), FactionId(1));
    let tower = world.spawn_building(owner, BuildingKind::Watchtower, (20, 20));
    let center = world.buildings[&tower].center();
    let catapult = world.spawn_unit(
        invader,
        UnitKind::Siege,
        Vec2::new(center.x + UnitKind::Siege.spec().range, center.y),
    );
    world.recompute_vision();
    world.step(&[(
        invader,
        Command::Attack {
            units: vec![catapult],
            target: tower,
        },
    )]);
    assert!(world.buildings[&tower].hp < BuildingKind::Watchtower.spec().max_hp);
    assert_eq!(world.units[&catapult].hp, UnitKind::Siege.spec().max_hp);
}

#[test]
fn attrition_prediction_tracks_ownership_supply_and_dead_wagons() {
    let mut world = World::new_skirmish(7, &["Rome", "Egypt"]);
    world.allegiance_complete.insert(FactionId(1));
    world.units.clear();
    let tile = world
        .buildings
        .values()
        .find(|b| b.owner == FactionId(1) && b.kind == BuildingKind::City)
        .unwrap()
        .tile;
    let invader = stationary(&mut world, FactionId(0), UnitKind::Hoplite, tile);
    let scout = stationary(&mut world, FactionId(0), UnitKind::Scout, tile);
    let enemy_wagon = stationary(&mut world, FactionId(1), UnitKind::SupplyWagon, tile);
    assert_eq!(
        world.attrition_field().status(&world.units[&invader]),
        AttritionState::Exposed
    );
    assert_eq!(
        world.attrition_field().status(&world.units[&scout]),
        AttritionState::Safe
    );
    assert_eq!(
        world.attrition_field().status(&world.units[&enemy_wagon]),
        AttritionState::Safe
    );
    let wagon = stationary(&mut world, FactionId(0), UnitKind::SupplyWagon, tile);
    assert_eq!(
        world.attrition_field().status(&world.units[&invader]),
        AttritionState::Supplied
    );
    world.units.get_mut(&wagon).unwrap().hp = 0;
    assert_eq!(
        world.attrition_field().status(&world.units[&invader]),
        AttritionState::Exposed
    );
    world.tick = Tick(ATTRITION_INTERVAL - 1);
    let hp = world.units[&invader].hp;
    world.step(&[]);
    assert_eq!(world.units[&invader].hp, hp - ATTRITION_DAMAGE);
    let index = world.map.index(tile.0, tile.1).unwrap();
    world.map.owners[index] = Some(FactionId(0));
    assert_eq!(
        world.attrition_field().status(&world.units[&invader]),
        AttritionState::Safe
    );
    world.map.owners[index] = None;
    assert_eq!(
        world.attrition_field().status(&world.units[&invader]),
        AttritionState::Safe
    );
}

#[test]
fn allegiance_cost_rejects_invalid_producers_and_duplicate_requests() {
    let mut world = World::new_skirmish(7, &["Rome", "Egypt"]);
    let owner = FactionId(0);
    let tower = world.spawn_building(owner, BuildingKind::Watchtower, (10, 10));
    let other = world.spawn_building(owner, BuildingKind::Watchtower, (11, 10));
    let enemy = world.spawn_building(FactionId(1), BuildingKind::Watchtower, (12, 10));
    let library = world
        .buildings
        .values()
        .find(|b| b.owner == owner && b.kind == BuildingKind::Library)
        .unwrap()
        .id;
    assert_eq!(
        world.allegiance_cost(owner),
        Resources::new(0, 0, 60, 60, 0, 0)
    );
    world.factions.get_mut(&owner).unwrap().tech.science = 1;
    assert_eq!(
        world.allegiance_cost(owner),
        Resources::new(0, 0, 55, 55, 0, 0)
    );
    world.factions.get_mut(&owner).unwrap().tech.science = 0;
    world.factions.get_mut(&owner).unwrap().resources = Resources::new(0, 0, 59, 60, 0, 0);
    world.apply_command(owner, &allegiance_order(tower));
    assert_eq!(world.allegiance(owner), AllegianceStatus::Available);
    world.factions.get_mut(&owner).unwrap().resources.metal = 120;
    world.factions.get_mut(&owner).unwrap().resources.wealth = 120;
    let dead = world.spawn_building(owner, BuildingKind::Watchtower, (13, 10));
    world.buildings.get_mut(&dead).unwrap().hp = 0;
    for invalid in [enemy, library, dead, EntityId(u32::MAX)] {
        world.apply_command(owner, &allegiance_order(invalid));
    }
    assert_eq!(world.factions[&owner].resources.metal, 120);
    world.apply_command(owner, &allegiance_order(tower));
    world.apply_command(owner, &allegiance_order(other));
    assert_eq!(world.factions[&owner].resources.metal, 60);
    assert_eq!(world.factions[&owner].resources.wealth, 60);
    assert_eq!(world.allegiance(owner), AllegianceStatus::Researching(400));
    assert_eq!(world.research_jobs(owner).count(), 1);
}

#[test]
fn allegiance_cancels_on_tower_destruction_and_survives_after_completion() {
    let mut world = World::new_skirmish(7, &["Rome", "Egypt"]);
    let owner = FactionId(0);
    world.factions.get_mut(&owner).unwrap().resources = Resources::new(0, 0, 180, 180, 0, 0);
    let tower = world.spawn_building(owner, BuildingKind::Watchtower, (10, 10));
    world.apply_command(owner, &allegiance_order(tower));
    world.buildings.get_mut(&tower).unwrap().hp = 0;
    world.cleanup_destroyed();
    world.step_research(&mut TickReport::default());
    assert_eq!(world.allegiance(owner), AllegianceStatus::Available);
    assert_eq!(world.border_attrition_damage(owner), 0);
    let replacement = world.spawn_building(owner, BuildingKind::Watchtower, (11, 10));
    world.apply_command(owner, &allegiance_order(replacement));
    for _ in 0..399 {
        world.step_research(&mut TickReport::default());
    }
    assert_eq!(world.allegiance(owner), AllegianceStatus::Researching(1));
    world.step_research(&mut TickReport::default());
    assert_eq!(world.allegiance(owner), AllegianceStatus::Complete);
    world.buildings.get_mut(&replacement).unwrap().hp = 0;
    world.cleanup_destroyed();
    world.apply_command(owner, &allegiance_order(replacement));
    assert_eq!(world.allegiance(owner), AllegianceStatus::Complete);
    assert_eq!(world.border_attrition_damage(owner), 6);
    assert_eq!(world.factions[&owner].resources.metal, 60);
}

#[test]
fn allegiance_damage_uses_territory_owner_and_preserves_immunity() {
    let mut world = World::new_skirmish(7, &["Rome", "Egypt"]);
    let defender = FactionId(0);
    let attacker = FactionId(1);
    let tile = world
        .buildings
        .values()
        .find(|b| b.owner == defender && b.kind == BuildingKind::City)
        .unwrap()
        .tile;
    let exposed = stationary(&mut world, attacker, UnitKind::Hoplite, tile);
    let scout = stationary(&mut world, attacker, UnitKind::Scout, tile);
    let supplied = stationary(
        &mut world,
        attacker,
        UnitKind::Hoplite,
        (tile.0 + 6, tile.1),
    );
    let wagon = stationary(
        &mut world,
        attacker,
        UnitKind::SupplyWagon,
        (tile.0 + 6, tile.1),
    );
    let idx = world.map.index(tile.0 + 6, tile.1).unwrap();
    world.map.owners[idx] = Some(defender);
    let exposed_hp = world.units[&exposed].hp;
    let scout_hp = world.units[&scout].hp;
    let supplied_hp = world.units[&supplied].hp;
    let wagon_hp = world.units[&wagon].hp;
    world.tick = Tick(ATTRITION_INTERVAL);
    world.step_attrition();
    assert_eq!(world.units[&exposed].hp, exposed_hp);
    world.allegiance_complete.insert(attacker);
    world.step_attrition();
    assert_eq!(world.units[&exposed].hp, exposed_hp);
    world.allegiance_complete.insert(defender);
    world.step_attrition();
    assert_eq!(world.units[&exposed].hp, exposed_hp - 6);
    assert_eq!(world.units[&scout].hp, scout_hp);
    assert_eq!(world.units[&supplied].hp, supplied_hp);
    assert_eq!(world.units[&wagon].hp, wagon_hp);
}
