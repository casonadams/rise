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

fn quiet_view(viewer: FactionId) -> RenderOverlay {
    RenderOverlay {
        viewer,
        labels: rise_render::sites::SiteLabels::Hidden,
        select_rect: None,
        march: None,
        flight: None,
        placement: None,
    }
}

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
    let overlay = quiet_view(FactionId(0));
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

fn visible_zone_markers(
    ctx: &CanvasRenderingContext2d,
    cam: &IsoCamera,
    center: Vec2,
    owner: FactionId,
) -> usize {
    let tint = rise_render::faction_rgb(owner);
    let delta =
        (rise_core::sim::CAPTURE_RADIUS as f32 * std::f32::consts::FRAC_1_SQRT_2).round() as i32;
    [(-1, -1), (-1, 1), (1, -1), (1, 1)]
        .into_iter()
        .filter(|(x, y)| {
            let edge = Vec2::new(center.x + delta * x, center.y + delta * y);
            let (sx, sy) = cam.world_to_screen(edge);
            ctx.get_image_data((sx - 4.).into(), (sy - 4.).into(), 8., 8.)
                .unwrap()
                .data()
                .0
                .chunks_exact(4)
                .filter(|p| {
                    p[0].abs_diff(tint.r) < 15
                        && p[1].abs_diff(tint.g) < 15
                        && p[2].abs_diff(tint.b) < 15
                })
                .count()
                > 8
        })
        .count()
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
        renderer.render(world, &cam, &[], quiet_view(viewer));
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
        assert_eq!(visible_zone_markers(&ctx, &cam, center, FactionId(0)), 4);
    }
    assert!(!shows_badge(&world, viewer));
    assert_eq!(visible_zone_markers(&ctx, &cam, center, FactionId(0)), 0);
    world
        .vision
        .get_mut(&viewer)
        .unwrap()
        .reveal_circle(&world.map, x, y, 2);
    assert!(shows_badge(&world, viewer));
    assert_eq!(visible_zone_markers(&ctx, &cam, center, FactionId(0)), 4);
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
    let overlay = quiet_view(viewer);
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

#[wasm_bindgen_test]
fn uncharted_rivers_and_plains_look_identical_until_scouted() {
    use rise_core::{
        Nation, Visibility,
        sim::{Landscape, Skirmish},
    };
    let (canvas, renderer, ctx) = marker_canvas("test-uncharted-river");
    let viewer = FactionId(0);
    let overlay = quiet_view(viewer);
    let mut camera = IsoCamera::new(640., 480.);
    let pos = Vec2::from_tile(24, 21);
    camera.focus_world(pos);
    let capture = |world: &World| {
        renderer.render(world, &camera, &[], overlay);
        ctx.get_image_data(308., 232., 24., 16.).unwrap().data().0
    };
    let sample = |landscape| {
        let mut world = World::new_game(
            53,
            &[("A", Nation::by_index(0)), ("B", Nation::by_index(1))],
            Skirmish {
                landscape,
                ..Default::default()
            },
        );
        assert_eq!(world.visibility_at(viewer, 24, 21), Visibility::Unexplored);
        let hidden = capture(&world);
        world
            .vision
            .get_mut(&viewer)
            .unwrap()
            .reveal_circle(&world.map, 24, 21, 5);
        (hidden, capture(&world))
    };
    let (plains, dry) = sample(Landscape::Heartland);
    let (river, wet) = sample(Landscape::Riverlands);
    assert!(dry != wet, "the revealed terrain samples should differ");
    assert!(plains == river, "unexplored land leaked through the fog");
    canvas.remove();
}

#[wasm_bindgen_test]
fn a_rally_flag_stays_readable_on_top_of_a_building() {
    let (canvas, renderer, ctx) = marker_canvas("test-rally-on-building");
    let mut world = World::new_skirmish(77, &["North", "South"]);
    let viewer = FactionId(0);
    let site = |kind| {
        world
            .buildings
            .values()
            .find(|b| b.kind == kind && b.owner == viewer)
            .unwrap()
    };
    let city = site(BuildingKind::City).id;
    let target = site(BuildingKind::Library).center();
    world.apply_command(
        viewer,
        &Command::SetRally {
            building: city,
            target,
        },
    );
    let mut camera = IsoCamera::new(640., 480.);
    camera.zoom = 2.5;
    camera.focus_world(target);
    renderer.render(&world, &camera, &[city], quiet_view(viewer));
    let (x, y) = camera.world_to_screen(target);
    let cloth = ctx
        .get_image_data(
            (x + 3. * camera.zoom).into(),
            (y - 14. * camera.zoom).into(),
            1.,
            1.,
        )
        .unwrap()
        .data()
        .0;
    assert_eq!(cloth, [255, 220, 120, 255]);
    canvas.remove();
}

#[wasm_bindgen_test]
fn choosing_a_mine_marks_open_hills_without_a_pointer() {
    let (canvas, renderer, ctx) = marker_canvas("test-hill-site");
    let mut world = World::new_skirmish(91, &["A", "B"]);
    let ground = world.map.index(8, 10).unwrap();
    world.map.tiles[ground] = rise_core::Terrain::Hill;
    let mut cam = IsoCamera::new(640.0, 480.0);
    cam.focus_tile(8, 10);
    let frame = |world: &World, placement| {
        let overlay = RenderOverlay {
            placement,
            ..quiet_view(FactionId(0))
        };
        renderer.render(world, &cam, &[], overlay);
        let (x, y) = cam.world_to_screen(Vec2::from_tile(8, 10));
        ctx.get_image_data((x - 8.0).into(), y.into(), 16., 8.)
            .unwrap()
            .data()
            .0
    };
    let choosing = Some(rise_render::Placement::Choosing(BuildingKind::Mine));
    assert_ne!(frame(&world, None), frame(&world, choosing));
    world.map.tiles[ground] = rise_core::Terrain::Grass;
    assert_eq!(frame(&world, None), frame(&world, choosing));
    canvas.remove();
}

#[wasm_bindgen_test]
fn world_maps_mask_unseen_resources_and_change_when_scouted() {
    use rise_render::MapMode;
    let (canvas, renderer, ctx) = marker_canvas("test-overview");
    let owner = FactionId(0);
    let world = World::new_skirmish(77, &["A", "B"]);
    let mut cam = IsoCamera::new(640., 480.);
    cam.focus_tile(8, 8);
    let overlay = quiet_view(owner);
    let tile = (24, 24);
    let index = world.map.index(tile.0, tile.1).unwrap();
    for mode in [
        MapMode::Territory,
        MapMode::Resources,
        MapMode::Trade(rise_render::overview::RouteMap::Network),
    ] {
        cam.map = mode;
        let (x, y, side) = cam.minimap_bounds();
        let at = |world: &World| {
            renderer.render(world, &cam, &[], overlay);
            let dx = x + side * (tile.0 as f32 + 0.5) / world.map.width as f32;
            let dy = y + side * (tile.1 as f32 + 0.5) / world.map.height as f32;
            ctx.get_image_data(f64::from(dx) - 6., f64::from(dy) - 6., 12., 12.)
                .unwrap()
                .data()
                .0
        };
        let mut altered = world.clone();
        let before = at(&world);
        altered.map.tiles[index] = rise_core::Terrain::Bridge;
        altered.map.owners[index] = Some(FactionId(1));
        let node = rise_core::ResourceNode {
            id: EntityId(900_000),
            kind: rise_core::ResourceKind::Metal,
            pos: Vec2::from_tile(tile.0, tile.1),
            remaining: 300,
        };
        altered.nodes.insert(node.id, node);
        assert_eq!(at(&altered), before);
        altered
            .vision
            .get_mut(&owner)
            .unwrap()
            .reveal_circle(&altered.map, tile.0, tile.1, 2);
        assert_ne!(at(&altered), before);
    }
    canvas.remove();
}

#[wasm_bindgen_test]
fn a_queued_path_keeps_a_readable_number_on_the_first_marker() {
    use rise_core::sim::{March, MarchMode, Queueing};
    let (canvas, renderer, ctx) = marker_canvas("test-route-numbers");
    let mut world = World::new_skirmish(32, &["North", "South"]);
    let viewer = FactionId(0);
    let mut cam = IsoCamera::new(640., 480.);
    cam.focus_tile(25, 25);
    cam.zoom = 2.;
    let first = Vec2::from_tile(25, 25);
    let second = Vec2::from_tile(26, 25);
    let ids = assign_orders(&mut world, viewer, first, second);
    let stop = March {
        queueing: Queueing::Append,
        ..March::new(second, MarchMode::Move)
    };
    world.apply_command(viewer, &stop.command(vec![ids[0]]));
    let overlay = quiet_view(viewer);
    renderer.render(&world, &cam, &ids[..1], overlay);
    let (x, y) = cam.world_to_screen(first);
    let data = ctx
        .get_image_data((x - 3.).into(), (y - 3.).into(), 6., 6.)
        .unwrap()
        .data()
        .0;
    let ink = data
        .chunks_exact(4)
        .filter(|p| p[0] > 200 && p[1] > 180 && p[2] < 210)
        .count();
    assert!(
        ink >= 3,
        "The gold numeral must remain visible over the destination"
    );
    canvas.remove();
}

#[wasm_bindgen_test]
fn the_number_and_health_preferences_only_mark_visible_units() {
    use rise_render::presentation::{HealthBars, Identity, Motion, Presentation};
    let (canvas, mut renderer, ctx) = marker_canvas("player-numbers");
    let mut world = World::new_skirmish(28, &["Luna", "Sol"]);
    let scout = world
        .units
        .values_mut()
        .find(|u| u.owner == FactionId(0) && u.kind == UnitKind::Scout)
        .unwrap();
    scout.pos = Vec2::from_tile(23, 22);
    let mut cam = IsoCamera::new(640., 480.);
    cam.focus_world(scout.pos);
    world.recompute_vision();
    let mut sample = |viewer, health, identity| {
        renderer.set_presentation(Presentation {
            health,
            identity,
            motion: Motion::Reduced,
        });
        let overlay = quiet_view(viewer);
        renderer.render(&world, &cam, &[], overlay);
        ctx.get_image_data(293., 155., 54., 85.).unwrap().data().0
    };
    for viewer in [FactionId(0), FactionId(1)] {
        let visible = viewer == FactionId(0);
        let plain = sample(viewer, HealthBars::Automatic, Identity::Colors);
        let bars = sample(viewer, HealthBars::Always, Identity::Colors);
        let numbered = sample(viewer, HealthBars::Always, Identity::Numbered);
        assert_eq!(plain != bars, visible);
        assert_eq!(bars != numbered, visible);
        assert_eq!(
            plain,
            sample(viewer, HealthBars::Selected, Identity::Colors)
        );
    }
    canvas.remove();
}

#[wasm_bindgen_test]
fn reduced_motion_holds_city_flags_steady() {
    use rise_render::presentation::{Motion, Presentation};
    let (canvas, mut renderer, ctx) = marker_canvas("flag-motion");
    let mut world = World::new_skirmish(55, &["A", "B"]);
    let viewer = FactionId(0);
    let home = world
        .buildings
        .values()
        .find(|b| b.kind == BuildingKind::City && b.owner == viewer)
        .unwrap();
    let mut cam = IsoCamera::new(640., 480.);
    cam.focus_world(home.center());
    let overlay = quiet_view(viewer);
    for motion in [Motion::Full, Motion::Reduced] {
        renderer.set_presentation(Presentation {
            motion,
            ..Presentation::default()
        });
        let sample = |world: &World| {
            renderer.render(world, &cam, &[], overlay);
            ctx.get_image_data(340., 140., 100., 100.).unwrap().data().0
        };
        let before = sample(&world);
        world.tick.0 += 14;
        assert_eq!(sample(&world) == before, motion == Motion::Reduced);
    }
    canvas.remove();
}

#[wasm_bindgen_test]
fn trade_map_distinguishes_a_proposal_from_an_active_route() {
    use rise_render::{MapMode, overview::RouteMap};
    let (canvas, renderer, ctx) = marker_canvas("chart-routes");
    let viewer = FactionId(0);
    let mut world = World::new_skirmish(77, &["Port", "Shore"]);
    let mut city = world
        .trade_terminals(viewer, UnitKind::Caravan)
        .next()
        .unwrap()
        .clone();
    let origin = city.id;
    let destination = EntityId(9900);
    city.id = destination;
    city.tile = (27, 8);
    world.buildings.insert(destination, city);
    let unit = world
        .units
        .values_mut()
        .find(|u| u.owner == viewer)
        .unwrap();
    unit.kind = UnitKind::Caravan;
    let plan = rise_core::sim::RouteOrder {
        carrier: unit.id,
        origin,
        destination,
    };
    let overlay = quiet_view(viewer);
    let draw = |world: &World, mode: RouteMap| {
        let mut camera = IsoCamera::new(640., 480.);
        camera.map = MapMode::Trade(mode);
        renderer.render(world, &camera, &[], overlay);
        let (left, top, side) = camera.minimap_bounds();
        let hubs = rise_render::overview::Hub::chart(world, viewer, side.into());
        let (x, y) = hubs[0].point;
        let center = (x + hubs[1].point.0) * 0.5;
        ctx.get_image_data(
            f64::from(left) + center - 22.,
            f64::from(top) + y - 4.,
            44.,
            8.,
        )
        .unwrap()
        .data()
        .0
    };
    let carrier = RouteMap::Carrier(plan.carrier);
    let before = draw(&world, carrier);
    let proposal = draw(&world, RouteMap::Review(plan));
    assert_ne!(before, proposal);
    world.apply_command(viewer, &plan.command());
    let active = draw(&world, carrier);
    assert_ne!(active, before);
    assert_ne!(active, proposal);
    canvas.remove();
}

#[wasm_bindgen_test]
fn coastal_motion_follows_game_time_and_stops_for_reduced_motion() {
    use rise_render::presentation::{Motion, Presentation};
    let (canvas, mut renderer, ctx) = marker_canvas("coastal-motion");
    let mut world = World::new_skirmish(17, &["Harbor", "Ridge"]);
    let viewer = FactionId(0);
    world
        .vision
        .get_mut(&viewer)
        .unwrap()
        .reveal_circle(&world.map, 6, 6, 14);
    world.buildings.clear();
    world.units.clear();
    let mut cam = IsoCamera::new(640., 480.);
    cam.focus_tile(5, 5);
    for motion in [Motion::Reduced, Motion::Full] {
        renderer.set_presentation(Presentation {
            motion,
            ..Presentation::default()
        });
        let sample = |world: &World| {
            renderer.render(world, &cam, &[], quiet_view(viewer));
            ctx.get_image_data(168., 48., 364., 264.).unwrap().data().0
        };
        world.tick.0 = 0;
        let paused = sample(&world);
        assert!(paused == sample(&world));
        world.tick.0 = 82;
        let advanced = sample(&world);
        assert_eq!(paused == advanced, motion == Motion::Reduced);
        world.tick.0 = 0;
        assert!(paused == sample(&world));
    }
    canvas.remove();
}

fn ink_near(ctx: &CanvasRenderingContext2d, (x, y): (f32, f32), rgb: [u8; 3]) -> usize {
    ctx.get_image_data((x - 60.).into(), (y - 76.).into(), 120., 94.)
        .unwrap()
        .data()
        .0
        .chunks_exact(4)
        .filter(|p| p[..3] == rgb)
        .count()
}

#[wasm_bindgen_test]
fn target_brackets_follow_visible_contact_and_never_reveal_a_hidden_unit() {
    let (canvas, renderer, ctx) = marker_canvas("order-contact");
    let mut world = World::new_skirmish(28, &["Luna", "Sol"]);
    let viewer = FactionId(0);
    let pos = Vec2::from_tile(23, 22);
    let rival = world
        .units
        .values_mut()
        .find(|u| u.owner != viewer)
        .unwrap();
    rival.pos = pos;
    let target = rival.id;
    let guard = world
        .units
        .values_mut()
        .find(|u| u.owner == viewer)
        .unwrap();
    guard.pos = Vec2::from_tile(20, 25);
    guard.kind = UnitKind::Hoplite;
    guard.order = Order::Attack(target);
    let id = guard.id;
    world.recompute_vision();
    let mut cam = IsoCamera::new(640., 480.);
    cam.focus_world(pos);
    cam.zoom = 1.7;
    let draw = |world: &World, selection: &[EntityId], color| {
        renderer.render(world, &cam, selection, quiet_view(viewer));
        ink_near(&ctx, cam.world_to_screen(pos), color)
    };
    let coral = [255, 149, 116];
    assert_eq!(draw(&world, &[], coral), 0);
    assert!(draw(&world, &[id], coral) > 12);
    world.units.get_mut(&id).unwrap().pos = Vec2::from_tile(1, 1);
    world.recompute_vision();
    assert_eq!(draw(&world, &[id], coral), 0);
    world.units.get_mut(&target).unwrap().owner = viewer;
    world.units.get_mut(&id).unwrap().order = Order::Duty(rise_core::Duty::Escorting(target));
    world.recompute_vision();
    let teal = [129, 246, 237];
    assert_eq!(draw(&world, &[], teal), 0);
    assert!(draw(&world, &[id], teal) > 8);
    canvas.remove();
}

#[wasm_bindgen_test]
fn gold_markers_frame_a_selected_workers_job() {
    let (canvas, renderer, ctx) = marker_canvas("order-jobs");
    let world = World::new_skirmish(17, &["Luna", "Sol"]);
    let viewer = FactionId(0);
    let farm = world
        .buildings
        .values()
        .find(|b| b.owner == viewer && b.kind == BuildingKind::Farm)
        .unwrap();
    let citizen = world
        .units
        .values()
        .find(|u| u.order == Order::Work(farm.id))
        .unwrap();
    let mut cam = IsoCamera::new(640., 480.);
    cam.focus_world(farm.center());
    let draw = |selection: &[EntityId]| {
        renderer.render(&world, &cam, selection, quiet_view(viewer));
        ink_near(&ctx, cam.world_to_screen(farm.center()), [255, 223, 133])
    };
    assert!(draw(&[citizen.id]) > draw(&[]) + 8);
    canvas.remove();
}

#[wasm_bindgen_test]
fn the_gold_survey_reaches_the_minimap_only_while_previewing_an_open_site() {
    use rise_core::{
        Nation,
        sim::{Landscape, Opening},
    };
    use rise_render::{Placement, PlacementGhost, art::Sprite};
    let (canvas, renderer, ctx) = marker_canvas("neutral-land");
    let mut world = World::new_free_play(
        127,
        ("Home", Nation::Rome),
        Landscape::Heartland,
        Opening::Classical,
    );
    let owner = FactionId(0);
    let kind = BuildingKind::City;
    let suggest = |w: &World| rise_render::next_site(w, owner, kind, (8, 8)).unwrap();
    let home = world.frontier_survey(owner, kind, suggest(&world)).unwrap();
    assert!(home.open_tiles().is_empty());
    let scout = world
        .units
        .values()
        .find(|u| u.kind == UnitKind::Scout)
        .unwrap()
        .id;
    world.apply_command(
        owner,
        &Command::Move {
            units: vec![scout],
            target: Vec2::from_tile(20, 20),
        },
    );
    for _ in 0..20 * rise_core::TICKS_PER_SECOND {
        world.step(&[]);
    }
    let tile = suggest(&world);
    let survey = world.frontier_survey(owner, kind, tile).unwrap();
    assert!(!survey.open_tiles().is_empty());
    let mut cam = IsoCamera::new(640., 480.);
    cam.focus_world(Vec2::from_tile(tile.0, tile.1));
    let (x, y, side) = cam.minimap_bounds();
    let frame = |placement| {
        renderer.render(
            &world,
            &cam,
            &[],
            RenderOverlay {
                placement,
                ..quiet_view(owner)
            },
        );
        ctx.get_image_data(x.into(), y.into(), side.into(), side.into())
            .unwrap()
            .data()
            .0
    };
    let base = frame(Some(Placement::Choosing(kind)));
    let target = PlacementGhost {
        kind,
        tile,
        sprite: Sprite::building(kind, world.factions[&owner].age),
        valid: true,
    };
    assert_ne!(frame(Some(Placement::Preview(target))), base);
    let taken = PlacementGhost {
        tile: (8, 8),
        valid: false,
        ..target
    };
    assert_eq!(frame(Some(Placement::Preview(taken))), base);
    assert_eq!(frame(None), base);
    canvas.remove();
}
