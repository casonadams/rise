use super::*;
use rise_core::{FactionId, Nation, Vec2};

fn merchants() -> (MatchState, RouteOrder) {
    let mut game = MatchState::solo(17, "Port", Nation::Rome);
    game.camera = rise_render::IsoCamera::new(960., 720.);
    let owner = game.local_faction;
    let mut city = game
        .world
        .trade_terminals(owner, UnitKind::Caravan)
        .next()
        .unwrap()
        .clone();
    let origin = city.id;
    let destination = EntityId(903);
    city.id = destination;
    city.city_name = game
        .world
        .trade_terminals(FactionId(1), UnitKind::Caravan)
        .next()
        .unwrap()
        .city_name;
    city.tile = (17, 14);
    game.world.buildings.insert(destination, city);
    let carrier = EntityId(902);
    for id in [EntityId(901), carrier] {
        game.world.units.insert(
            id,
            Unit {
                id,
                owner,
                kind: UnitKind::Caravan,
                pos: Vec2::from_tile(8, 8),
                hp: UnitKind::Caravan.spec().max_hp,
                order: Order::Idle,
                service: Default::default(),
                cooldown: 0,
            },
        );
    }
    game.selected = vec![carrier];
    game.world.recompute_borders();
    game.world.recompute_vision();
    game.show_map(MapMode::Trade(RouteMap::Network));
    (
        game,
        RouteOrder {
            origin,
            destination,
            carrier,
        },
    )
}

fn pick(game: &mut MatchState, plan: RouteOrder) {
    let (left, top, size) = game.camera.minimap_bounds();
    let hubs = Hub::chart(&game.world, game.local_faction, size.into());
    assert_eq!(hubs.len(), 2);
    let first = hubs
        .iter()
        .find(|h| h.id == plan.origin)
        .unwrap()
        .label
        .unwrap();
    let last = hubs
        .iter()
        .find(|h| h.id == plan.destination)
        .unwrap()
        .point;
    game.handle_click(
        left + first.x as f32,
        top + first.y as f32,
        ClickKind::Select,
    );
    let (x, y) = (left + last.0 as f32, top + last.1 as f32);
    game.handle_hover(x, y);
    assert_eq!(game.hud().inspection.unwrap().hint, "Review route");
    game.handle_click(x, y, ClickKind::Select);
}

#[test]
fn map_uses_the_selected_carrier_and_accepts_labels_as_well_as_markers() {
    let (mut game, plan) = merchants();
    assert_eq!(
        game.hud().shipping.unwrap().neighbors,
        Some((EntityId(901), EntityId(901)))
    );
    pick(&mut game, plan);
    assert_eq!(game.hud().shipping.unwrap().confirm, Some(plan));
    assert!(game.pending_commands.is_empty());
    game.confirm_route(plan);
    assert_eq!(game.pending_commands, [plan.command()]);
    assert_eq!(
        game.camera.map,
        MapMode::Trade(RouteMap::Carrier(plan.carrier))
    );
    game.confirm_route(plan);
    assert_eq!(game.pending_commands.len(), 1);
}

#[test]
fn cancelling_or_losing_a_trade_stop_invalidates_review() {
    let (mut game, plan) = merchants();
    pick(&mut game, plan);
    game.handle_click(40., 40., ClickKind::Order);
    game.confirm_route(plan);
    assert!(game.pending_commands.is_empty());
    pick(&mut game, plan);
    game.world
        .buildings
        .get_mut(&plan.destination)
        .unwrap()
        .owner = FactionId(1);
    game.confirm_route(plan);
    assert_eq!(game.hud().shipping.unwrap().confirm, None);
    assert!(game.pending_commands.is_empty());
}

#[test]
fn shipping_ignores_rivals_and_recovers_when_a_carrier_is_lost() {
    let (mut game, plan) = merchants();
    game.world.units.get_mut(&plan.carrier).unwrap().owner = FactionId(1);
    game.show_map(game.camera.map);
    assert_eq!(
        game.camera.map,
        MapMode::Trade(RouteMap::Carrier(EntityId(901)))
    );
    assert_eq!(game.hud().shipping.unwrap().neighbors, None);
    game.world.units.remove(&EntityId(901));
    game.show_map(game.camera.map);
    assert_eq!(game.camera.map, MapMode::Trade(RouteMap::Network));
    assert!(game.hud().shipping.is_none());
}

#[test]
fn choosing_a_third_stop_compares_it_to_the_same_starting_point() {
    let (mut game, plan) = merchants();
    pick(&mut game, plan);
    let mut city = game.world.buildings[&plan.origin].clone();
    let third = EntityId(906);
    city.id = third;
    city.tile = (10, 23);
    game.world.buildings.insert(city.id, city);
    let (left, top, side) = game.camera.minimap_bounds();
    let (x, y) = Hub::chart(&game.world, game.local_faction, side.into())
        .into_iter()
        .find(|hub| hub.id == third)
        .unwrap()
        .point;
    game.handle_click(left + x as f32, top + y as f32, ClickKind::Select);
    assert_eq!(
        game.hud().shipping.unwrap().confirm,
        Some(RouteOrder {
            destination: third,
            ..plan
        })
    );
    assert!(game.pending_commands.is_empty());
}

#[test]
fn selecting_a_working_caravan_names_both_current_stops() {
    let (mut game, plan) = merchants();
    game.world
        .apply_command(game.local_faction, &plan.command());
    game.show_map(MapMode::Inset);
    let hint = game.hud().selection.task_hint.unwrap();
    let destination = game.world.buildings[&plan.destination].city_name.unwrap();
    assert!(hint.contains(&format!("Roma ↔ {destination}")), "{hint}");
}

#[test]
fn the_planner_explains_which_routes_open_a_road_and_shows_when_it_is_ready() {
    let (mut game, plan) = merchants();
    pick(&mut game, plan);
    let quote = game.hud().shipping.unwrap().instruction;
    assert!(quote.contains("Opens road"));
    assert!(quote.contains(&format!("+{ROAD_SPEED_BONUS}%")));
    game.confirm_route(plan);
    game.plan_solo();
    assert!(game.hud().shipping.unwrap().status.contains("Opens road"));
    for _ in 0..36 * rise_core::TICKS_PER_SECOND {
        game.tick_solo();
    }
    let panel = game.hud().shipping.unwrap();
    assert!(panel.status.contains("Road open"), "{panel:?}");
    assert!(panel.status.contains(&format!("+{ROAD_SPEED_BONUS}%")));
}
