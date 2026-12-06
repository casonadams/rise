#![cfg(target_arch = "wasm32")]

use rise_core::{BuildingKind, EntityId, FactionId, Order, UnitKind, Vec2, World};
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

#[wasm_bindgen_test]
fn move_diamonds_and_rally_flags_are_visible_only_for_selected_friendly_orders() {
    let document = web_sys::window().unwrap().document().unwrap();
    let canvas: HtmlCanvasElement = document
        .create_element("canvas")
        .unwrap()
        .dyn_into()
        .unwrap();
    canvas.set_id("test-order-markers");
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
    let frame = |selected: &[EntityId]| {
        renderer.render(&world, &cam, selected, overlay);
        let (mx, my) = cam.world_to_screen(target);
        let (rx, ry) = cam.world_to_screen(rally);
        [
            pixel(mx, my),
            pixel(rx + 3.0 * cam.zoom, ry - 14.0 * cam.zoom),
        ]
    };
    let blank = frame(&[]);
    let both = frame(&own);
    assert_ne!(
        both[0], blank[0],
        "missing move marker at scout destination"
    );
    assert_ne!(both[1], blank[1], "missing flag above city rally point");
    let scout_only = frame(&own[..1]);
    assert_eq!((&scout_only[0], &scout_only[1]), (&both[0], &blank[1]));
    let city_only = frame(&own[1..]);
    assert_eq!((&city_only[0], &city_only[1]), (&blank[0], &both[1]));
    assert_eq!(frame(&enemy), blank, "selection revealed opposing orders");
    canvas.remove();
}
