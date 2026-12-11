#![cfg(target_arch = "wasm32")]

use rise_core::sim::AllegianceStatus;
use rise_core::{
    BuildingKind, Command, EntityId, FactionId, Order, ResearchOrder, UnitKind, Vec2, World,
};
use rise_render::{IsoCamera, RenderOverlay, canvas2d::Canvas2dRenderer};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

wasm_bindgen_test_configure!(run_in_browser);

fn assign_orders(world: &mut World, owner: FactionId, target: Vec2, rally: Vec2) -> [EntityId; 2] {
    let scout = world
        .units
        .values_mut()
        .find(|u| u.owner == owner && u.kind == UnitKind::Scout)
        .unwrap();
    scout.order = Order::MoveTo(target);
    let city = world
        .buildings
        .values_mut()
        .find(|b| b.owner == owner && b.kind == BuildingKind::City)
        .unwrap();
    city.rally_point = Some(rally);
    [scout.id, city.id]
}

fn marker_canvas(
    id: &str,
) -> (
    HtmlCanvasElement,
    Canvas2dRenderer,
    CanvasRenderingContext2d,
) {
    let document = web_sys::window().unwrap().document().unwrap();
    let canvas: HtmlCanvasElement = document
        .create_element("canvas")
        .unwrap()
        .dyn_into()
        .unwrap();
    canvas.set_id(id);
    canvas.set_width(640);
    canvas.set_height(480);
    document.body().unwrap().append_child(&canvas).unwrap();
    let renderer = Canvas2dRenderer::attach(&canvas.id()).unwrap();
    let ctx: CanvasRenderingContext2d = canvas
        .get_context("2d")
        .unwrap()
        .unwrap()
        .dyn_into()
        .unwrap();
    (canvas, renderer, ctx)
}

#[wasm_bindgen_test]
fn move_diamonds_and_rally_flags_are_visible_only_for_selected_friendly_orders() {
    let (canvas, renderer, ctx) = marker_canvas("test-order-markers");
    let mut world = World::new_skirmish(77, &["Rome", "Sparta"]);
    let mut cam = IsoCamera::new(640.0, 480.0);
    cam.focus_tile(32, 32);
    let target = Vec2::from_tile(31, 32);
    let rally = Vec2::from_tile(33, 32);
    let own = assign_orders(&mut world, FactionId(0), target, rally);
    let enemy = assign_orders(&mut world, FactionId(1), target, rally);
    let overlay = RenderOverlay {
        viewer: FactionId(0),
        select_rect: None,
        placement: None,
    };
    let pixel = |x: f32, y: f32| {
        ctx.get_image_data(x.into(), y.into(), 1.0, 1.0)
            .unwrap()
            .data()
            .0
    };
    let frame = |world: &World, selected: &[EntityId]| {
        renderer.render(world, &cam, selected, overlay);
        let (mx, my) = cam.world_to_screen(target);
        let (rx, ry) = cam.world_to_screen(rally);
        [
            pixel(mx, my),
            pixel(rx + 3.0 * cam.zoom, ry - 14.0 * cam.zoom),
        ]
    };
    let blank = frame(&world, &[]);
    let both = frame(&world, &own);
    assert_ne!(
        both[0], blank[0],
        "missing move marker at scout destination"
    );
    assert_ne!(both[1], blank[1], "missing flag above city rally point");
    let scout_only = frame(&world, &own[..1]);
    assert_eq!((&scout_only[0], &scout_only[1]), (&both[0], &blank[1]));
    let city_only = frame(&world, &own[1..]);
    assert_eq!((&city_only[0], &city_only[1]), (&blank[0], &both[1]));
    assert_eq!(
        frame(&world, &enemy),
        blank,
        "selection revealed opposing orders"
    );
    world.units.get_mut(&own[0]).unwrap().order = Order::AttackMove {
        destination: target,
        target: None,
    };
    let attack = frame(&world, &own[..1]);
    assert_eq!(&attack[0][..3], &[255, 192, 142]);
    assert_eq!(frame(&world, &[]), blank);
    canvas.remove();
}

#[wasm_bindgen_test]
fn occupied_capital_badge_is_drawn_only_for_participants_or_current_vision() {
    let (canvas, renderer, ctx) = marker_canvas("test-city-occupation");
    let viewer = FactionId(2);
    let mut world = World::new_skirmish(77, &["Rome", "Egypt", "Greece"]);
    let city = world
        .buildings
        .values_mut()
        .find(|b| b.owner == FactionId(1) && b.kind == BuildingKind::City)
        .unwrap();
    city.hp = 1;
    let (id, (x, y), center) = (city.id, city.tile, city.center());
    let mut cam = IsoCamera::new(640.0, 480.0);
    cam.focus_tile(x, y);
    world
        .vision
        .get_mut(&viewer)
        .unwrap()
        .reveal_circle(&world.map, x, y, 2);
    let scout = world
        .units
        .values_mut()
        .find(|u| u.owner == FactionId(0))
        .unwrap();
    scout.kind = UnitKind::Hoplite;
    scout.pos = center;
    let unit = scout.id;
    world.recompute_vision();
    world.step(&[(
        FactionId(0),
        Command::Attack {
            units: vec![unit],
            target: id,
        },
    )]);

    let shows_badge = |world: &World, viewer| {
        renderer.render(
            world,
            &cam,
            &[],
            RenderOverlay {
                viewer,
                select_rect: None,
                placement: None,
            },
        );
        let (sx, sy) = cam.world_to_screen(center);
        ctx.get_image_data(f64::from(sx - 30.0), f64::from(sy - 43.0), 60.0, 14.0)
            .unwrap()
            .data()
            .0
            .chunks_exact(4)
            .any(|px| px == [17, 24, 39, 255])
    };
    for participant in [FactionId(0), FactionId(1)] {
        assert!(shows_badge(&world, participant));
    }
    assert!(!shows_badge(&world, viewer));
    world
        .vision
        .get_mut(&viewer)
        .unwrap()
        .reveal_circle(&world.map, x, y, 2);
    assert!(shows_badge(&world, viewer));
    canvas.remove();
}

#[wasm_bindgen_test]
fn attrition_markers_show_only_own_exposed_and_supplied_units() {
    let (canvas, renderer, ctx) = marker_canvas("test-attrition-markers");
    let mut world = World::new_skirmish(77, &["Rome", "Sparta"]);
    world.nodes.clear();
    let viewer = FactionId(0);
    let enemy = FactionId(1);
    let tower = world
        .buildings
        .values_mut()
        .find(|b| b.owner == enemy && b.kind == BuildingKind::Library)
        .unwrap();
    tower.kind = BuildingKind::Watchtower;
    tower.tile = (1, 1);
    let tower = tower.id;
    let pos = Vec2::from_tile(32, 32);
    let mut own = world.units.values().filter(|u| u.owner == viewer).cloned();
    let mut infantry = own.next().unwrap();
    let mut wagon = own.next().unwrap();
    infantry.kind = UnitKind::Hoplite;
    infantry.pos = pos;
    infantry.order = Order::Construct;
    wagon.kind = UnitKind::SupplyWagon;
    wagon.pos = Vec2::from_tile(34, 32);
    let unit = infantry.id;
    world.units.clear();
    world.units.insert(unit, infantry);
    let tile = world.map.index(32, 32).unwrap();
    world.map.owners[tile] = Some(enemy);
    world
        .vision
        .get_mut(&viewer)
        .unwrap()
        .reveal_circle(&world.map, 32, 32, 5);
    let mut cam = IsoCamera::new(640.0, 480.0);
    cam.focus_tile(32, 32);
    let overlay = RenderOverlay {
        viewer,
        select_rect: None,
        placement: None,
    };
    let markers = |world: &World| {
        renderer.render(world, &cam, &[], overlay);
        let (x, y) = cam.world_to_screen(pos);
        let pixels = ctx
            .get_image_data(f64::from(x - 15.0), f64::from(y - 8.0), 30.0, 16.0)
            .unwrap()
            .data()
            .0;
        let has = |color: [u8; 4]| pixels.chunks_exact(4).any(|px| px == color);
        (has([240, 90, 69, 255]), has([115, 217, 189, 255]))
    };
    assert_eq!(markers(&world), (false, false));
    world.step(&[(
        enemy,
        Command::Research(ResearchOrder::Allegiance { tower }),
    )]);
    let AllegianceStatus::Researching(remaining) = world.allegiance(enemy) else {
        unreachable!("expected active Watchtower research");
    };
    for _ in 0..remaining {
        world.step(&[]);
    }
    world.buildings.clear();
    assert_eq!(markers(&world), (true, false));
    let wagon_id = wagon.id;
    world.units.insert(wagon_id, wagon);
    assert_eq!(markers(&world), (false, true));
    world.units.get_mut(&wagon_id).unwrap().hp = 0;
    assert_eq!(markers(&world), (true, false));
    world.units.get_mut(&unit).unwrap().kind = UnitKind::Scout;
    assert_eq!(markers(&world), (false, false));
    world.units.get_mut(&unit).unwrap().kind = UnitKind::Hoplite;
    world.units.get_mut(&unit).unwrap().owner = enemy;
    world.map.owners[tile] = Some(viewer);
    assert_eq!(markers(&world), (false, false));
    canvas.remove();
}
