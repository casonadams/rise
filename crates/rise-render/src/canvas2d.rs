mod atlas;
mod aviation;
mod backdrop;
mod coast;
mod crossings;
mod effects;
mod frontier;
mod ground;
mod landmarks;
mod landscape;
mod minimap;
mod mission;
mod orders;
mod picture;
mod requests;
mod roads;
mod sailing;
mod service;
mod settlements;
mod shore;
mod sites;
mod sky;
mod standards;
mod town;
mod tracks;

use std::f64::consts::TAU;

use rise_core::sim::AttritionState;
use rise_core::{EntityId, FactionId, MerchantDeployment, UnitKind, Visibility, World};
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::art::Sprite;
use crate::battle::BattleView;
use crate::camera::IsoCamera;
use crate::mesh::{Mesh, Rgb, Vec3};
use crate::presentation::{Motion, Presentation};
use crate::primitives::{MeshKey, MeshLibrary};
use crate::scene::{
    DrawableBuilding, DrawableUnit, FrameScene, Placement, PlacementGhost, RenderOverlay,
    SelectRect, faction_color, faction_rgb,
};

const SUN_DIR: Vec3 = Vec3::new(-0.35, 0.86, 0.48);
const RARE_MARKER: &str = "#7dd3fc";

#[derive(Clone, Copy)]
struct AnimationTime {
    tick: rise_core::Tick,
    phase: f32,
}

impl AnimationTime {
    fn cycle(self, period: u64) -> f32 {
        ((self.tick.0 % period) as f32 + self.phase) / period as f32
    }

    fn angle(self, period: u64) -> f32 {
        self.cycle(period) * std::f32::consts::TAU
    }
}

pub struct Canvas2dRenderer {
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    meshes: MeshLibrary,
    ground: ground::GroundTextures,
    sky: sky::Sky,
    backdrop: backdrop::Backdrop,
    fog: coast::Fog,
    shore: shore::Shore,
    atlas: atlas::Atlas,
    chart: minimap::Chart,
    presentation: Presentation,
    system_motion: Option<web_sys::MediaQueryList>,
}

impl Canvas2dRenderer {
    pub fn attach(canvas_id: &str) -> Option<Self> {
        let window = web_sys::window()?;
        let document = window.document()?;
        let system_motion = match window.match_media("(prefers-reduced-motion: reduce)") {
            Ok(query) => query,
            Err(error) => {
                web_sys::console::warn_1(&error);
                None
            }
        };
        let canvas = document
            .get_element_by_id(canvas_id)?
            .dyn_into::<HtmlCanvasElement>()
            .ok()?;
        let ctx = canvas
            .get_context("2d")
            .ok()??
            .dyn_into::<CanvasRenderingContext2d>()
            .ok()?;
        let ground = ground::GroundTextures::new(&ctx, &document)?;
        Some(Self {
            canvas,
            ctx,
            meshes: MeshLibrary::default(),
            ground,
            sky: sky::Sky::new(&document)?,
            fog: coast::Fog::new(&document)?,
            backdrop: backdrop::Backdrop::new(&document)?,
            shore: shore::Shore::new(&document)?,
            atlas: atlas::Atlas::new()?,
            chart: minimap::Chart::new(&document)?,
            presentation: Presentation::default(),
            system_motion,
        })
    }

    pub fn set_presentation(&mut self, mut presentation: Presentation) {
        if presentation.motion == Motion::System {
            let reduced = self
                .system_motion
                .as_ref()
                .is_some_and(web_sys::MediaQueryList::matches);
            presentation.motion = if reduced {
                Motion::Reduced
            } else {
                Motion::Full
            };
        }
        self.presentation = presentation;
    }

    fn reduced_motion(&self) -> bool {
        self.presentation.motion == Motion::Reduced
    }

    fn animation(&self, world: &World, battle: &BattleView) -> AnimationTime {
        if self.reduced_motion() {
            AnimationTime {
                tick: rise_core::Tick(0),
                phase: 0.,
            }
        } else {
            AnimationTime {
                tick: world.tick,
                phase: battle.phase(),
            }
        }
    }

    pub fn sync_size(&self, cam: &mut IsoCamera) {
        let rect = self.canvas.get_bounding_client_rect();
        let scale = web_sys::window().map_or(1., |w| w.device_pixel_ratio().clamp(1., 2.));
        let width = rect.width().max(1.);
        let height = rect.height().max(1.);
        let w = (width * scale).round() as u32;
        let h = (height * scale).round() as u32;
        if self.canvas.width() != w || self.canvas.height() != h {
            self.canvas.set_width(w);
            self.canvas.set_height(h);
        }
        if let Err(error) =
            self.ctx
                .set_transform(f64::from(w) / width, 0., 0., f64::from(h) / height, 0., 0.)
        {
            web_sys::console::error_1(&error);
        }
        cam.viewport_w = width as f32;
        cam.viewport_h = height as f32;
    }

    pub fn render(
        &self,
        world: &World,
        cam: &IsoCamera,
        selected: &[EntityId],
        overlay: RenderOverlay,
    ) {
        self.render_battle(world, cam, selected, overlay, &BattleView::default());
    }

    pub fn render_battle(
        &self,
        world: &World,
        cam: &IsoCamera,
        selected: &[EntityId],
        overlay: RenderOverlay,
        battle: &BattleView,
    ) {
        let scene = FrameScene::project(world, overlay.viewer, cam, selected, battle)
            .preview(world, overlay);
        if cam.map.expanded() {
            self.draw_minimap(world, overlay, cam, &scene, battle);
            return;
        }
        let ctx = &self.ctx;
        let time = self.animation(world, battle);
        self.background(world, overlay.viewer, cam, time);
        self.draw_shipping(world, overlay.viewer, cam, time);
        self.sky(world, overlay.viewer, cam, time);
        self.mission_zone(world, cam, time);
        self.draw_districts(world, cam, selected, overlay);
        if let Some(survey) = &scene.survey {
            self.draw_open_land(cam, survey);
        }
        self.preview_reach(world, cam, overlay);
        self.draw_construction(world, cam, overlay.viewer);
        for building in &scene.buildings {
            if building.owner == overlay.viewer
                && building.selected
                && let Some(attack) = building.kind.attack_spec()
            {
                self.trace_reach(cam, (building.sx, building.sy), attack.range);
                ctx.set_stroke_style_str("rgba(250,204,107,0.45)");
                ctx.set_line_width(1.5);
                ctx.stroke();
            }
        }
        self.capture_zones(&scene, cam);
        let focus = self.draw_destinations(world, &scene, cam, selected, overlay.viewer);
        self.draw_nodes(&scene, cam, overlay.placement);
        self.draw_shoals(world, overlay.viewer, cam, time);
        self.draw_goods(world, overlay.viewer, cam);
        self.draw_landmarks(world, overlay.viewer, cam, time);
        if !self.reduced_motion() {
            self.draw_tracks(world, &scene, cam, overlay.viewer, battle);
        }
        self.flight_zones(world, cam, &scene, overlay);
        self.draw_entities(world, &scene, cam, overlay.viewer, battle);
        if !self.reduced_motion() {
            self.draw_effects(world.tick, cam, battle, selected);
        }
        if let Some(to) = focus {
            self.draw_target(cam, &scene, to);
        }
        self.draw_sites(world, cam, overlay, &scene, selected);
        if let Some(Placement::Preview(ghost)) = overlay.placement {
            self.draw_placement_ghost(ghost, cam);
        }
        if let Some(march) = overlay.march {
            self.formation_preview(world, cam, selected, overlay.viewer, march);
        }
        self.draw_airspace(&scene.airspace, cam, time);
        self.order_markers(world, cam, overlay.viewer, selected);
        self.team_markers(world, cam, overlay.viewer, time);
        if let Some(rect) = overlay.select_rect {
            self.draw_select_rect(rect);
        }
        self.draw_minimap(world, overlay, cam, &scene, battle);
    }

    fn trace_reach(&self, cam: &IsoCamera, (x, y): (f32, f32), distance: i32) {
        let (rx, ry) = reach_radii(cam, distance);
        trace_ellipse(&self.ctx, x, y, rx, ry);
    }

    fn highlight_sites(&self, cam: &IsoCamera, sites: impl Iterator<Item = (i32, i32)>) {
        let (ctx, (hw, hh)) = (&self.ctx, cam.tile_half_size());
        ctx.set_fill_style_str("rgba(112,239,193,0.35)");
        ctx.set_stroke_style_str("#a4ffe0");
        ctx.set_line_width(1.4);
        for (x, y) in sites {
            let (u, v) = cam.world_to_screen(rise_core::Vec2::from_tile(x, y));
            trace_diamond(ctx, u, v, hw * 0.91, hh * 0.91);
            ctx.fill();
            ctx.stroke();
        }
    }

    fn preview_reach(&self, world: &World, cam: &IsoCamera, overlay: RenderOverlay) {
        use rise_core::{BuildingKind, FIXED_SCALE, Vec2, sim::CITY_ECONOMIC_RADIUS};
        let Some(plan) = overlay.placement else {
            return;
        };
        if plan.kind() == BuildingKind::Harbor {
            self.highlight_sites(cam, world.coastal_sites(overlay.viewer));
            return;
        }
        if plan.kind() == BuildingKind::Mine {
            self.highlight_sites(cam, world.hill_mine_sites(overlay.viewer));
            return;
        }
        self.highlight_sites(
            cam,
            crate::suggested_sites(world, overlay.viewer, plan.kind()).into_iter(),
        );
        let Placement::Preview(site) = plan else {
            return;
        };
        let center = cam.world_to_screen(Vec2::from_tile(site.tile.0, site.tile.1));
        if let Some(attack) = site.kind.attack_spec() {
            self.trace_reach(cam, center, attack.range);
            self.ctx.set_stroke_style_str("rgba(255,182,121,0.8)");
            self.ctx.set_fill_style_str("rgba(245,153,74,.11)");
            self.ctx.fill();
            self.ctx.set_line_width(1.5);
            self.ctx.stroke();
        }
        if site.kind == BuildingKind::City {
            self.trace_reach(cam, center, CITY_ECONOMIC_RADIUS);
            self.ctx.set_stroke_style_str("#bafae2");
            self.ctx.set_fill_style_str("rgba(91,215,187,.15)");
            self.ctx.fill();
            self.ctx.set_line_width(1.5);
            self.ctx.stroke();
        }
        if matches!(site.kind, BuildingKind::City | BuildingKind::Fort)
            && world.settings().landscape != rise_core::sim::Landscape::Archipelago
        {
            let radius = world.factions[&overlay.viewer].claim_radius(site.kind);
            self.trace_reach(cam, center, radius * FIXED_SCALE);
            self.ctx.set_stroke_style_str("rgba(250,226,141,.52)");
            self.ctx.set_line_width(1.5);
            self.ctx.stroke();
        }
    }

    fn draw_districts(
        &self,
        world: &World,
        cam: &IsoCamera,
        selected: &[EntityId],
        overlay: RenderOverlay,
    ) {
        use rise_core::BuildingKind;
        if matches!(
            overlay.placement,
            Some(Placement::Choosing(
                BuildingKind::Mine | BuildingKind::Harbor
            ))
        ) {
            return;
        }
        let placing = overlay
            .placement
            .map(Placement::kind)
            .filter(|&kind| kind != BuildingKind::City);
        let linked = selected
            .first()
            .and_then(|id| world.buildings.get(id))
            .filter(|b| b.kind != BuildingKind::Airfield)
            .and_then(rise_core::Building::district_center);
        if placing.is_none() && linked.is_none() {
            return;
        }

        for city in world
            .buildings
            .values()
            .filter(|b| b.owner == overlay.viewer && b.kind == BuildingKind::City)
        {
            if placing.is_none() && linked != Some(city.id) {
                continue;
            }
            self.draw_district(world, cam, city, overlay, placing);
        }
    }

    fn draw_district(
        &self,
        world: &World,
        cam: &IsoCamera,
        city: &rise_core::Building,
        overlay: RenderOverlay,
        placing: Option<rise_core::BuildingKind>,
    ) {
        use rise_core::sim::{CITY_ECONOMIC_RADIUS, DistrictSite};
        let (sx, sy) = cam.world_to_screen(city.center());
        let Some(growth) = world.city_development(city.id) else {
            return;
        };
        let available = placing.is_none_or(|kind|matches!(world.district_site(overlay.viewer,kind,city.tile),DistrictSite::Available(id) if id == city.id));
        let selected_site = match overlay.placement {
            Some(Placement::Preview(site))
                if world.economic_city_for(overlay.viewer, site.kind, site.tile)
                    == Some(city.id) =>
            {
                Some(site)
            }
            None | Some(Placement::Choosing(_) | Placement::Preview(_)) => None,
        };
        let grows = placing.is_some_and(|k| growth.advances_with(k).is_some());
        let (wash, edge) = if !available {
            ("rgba(225,112,70,.075)", "#f3906d")
        } else if grows {
            ("rgba(247,202,99,.10)", "#ffdc82")
        } else {
            ("rgba(105,232,184,.055)", "#93e4b7")
        };
        self.trace_reach(cam, (sx, sy), CITY_ECONOMIC_RADIUS);
        self.ctx.set_fill_style_str(wash);
        self.ctx.fill();
        self.ctx.set_stroke_style_str(edge);
        self.ctx
            .set_line_width(if selected_site.is_some() { 2.1 } else { 1.1 });
        self.ctx.stroke();
        let Some(site) = selected_site.filter(|site| site.valid) else {
            return;
        };
        let (tx, ty) = cam.tile_to_screen(site.tile.0 as f32 + 0.5, site.tile.1 as f32 + 0.5);
        self.ctx.begin_path();
        self.ctx.move_to(sx.into(), sy.into());
        self.ctx.line_to(tx.into(), ty.into());
        self.ctx.stroke();
    }

    fn draw_tiles(
        &self,
        world: &World,
        viewer: FactionId,
        cam: &IsoCamera,
        finish: backdrop::Finish,
    ) {
        let ctx = &self.ctx;
        let (ox, oy) = cam.tile_to_screen(0.0, 0.0);
        let zoom = cam.zoom;
        let (hw, hh) = cam.tile_half_size();
        let margin = hw * 2.0;
        ctx.save();
        if let Err(err) = ctx.transform(zoom.into(), 0., 0., zoom.into(), ox.into(), oy.into()) {
            web_sys::console::error_1(&err);
            ctx.restore();
            return;
        }
        self.draw_island(world, cam);

        for y in 0..world.map.height {
            for x in 0..world.map.width {
                let (sx, sy) = cam.tile_to_screen(x as f32 + 0.5, y as f32 + 0.5);
                if !cam.contains(sx, sy, margin)
                    && world.map.terrain_at(x, y) != rise_core::Terrain::Bridge
                {
                    continue;
                }
                self.draw_single_tile(
                    world,
                    viewer,
                    finish,
                    &TileStamp {
                        x,
                        y,
                        sx: (sx - ox) / zoom,
                        sy: (sy - oy) / zoom,
                        hw: hw / zoom,
                        hh: hh / zoom,
                    },
                );
            }
        }
        ctx.restore();
        self.fog.paint(ctx, world, viewer, cam);
    }

    fn draw_single_tile(
        &self,
        world: &World,
        viewer: FactionId,
        finish: backdrop::Finish,
        tile: &TileStamp,
    ) {
        let terrain = world.map.terrain_at(tile.x, tile.y);
        if terrain == rise_core::Terrain::Bridge {
            self.bridge(&world.map, tile);
            return;
        }
        if world.visibility_at(viewer, tile.x, tile.y) != Visibility::Visible {
            return;
        }
        let ctx = &self.ctx;
        self.ground.soil(ctx, tile, terrain);
        if finish == backdrop::Finish::Loading {
            ground::detail(ctx, tile, terrain);
        }
        if world.map.contested_at(tile.x, tile.y) {
            trace_diamond(ctx, tile.sx, tile.sy, tile.hw, tile.hh);
            ctx.set_fill_style_str("rgba(235,159,67,.48)");
            ctx.fill();
        } else if let Some(owner) = world.map.owner_at(tile.x, tile.y) {
            self.draw_border(world, owner, tile);
        }
    }

    fn draw_nodes(&self, scene: &FrameScene, cam: &IsoCamera, placement: Option<Placement>) {
        let gathering = placement.is_none()
            && scene
                .units
                .iter()
                .any(|unit| unit.selected && unit.kind == UnitKind::Citizen);
        for node in &scene.nodes {
            if !cam.contains(node.sx, node.sy, 60.0 * cam.zoom) {
                continue;
            }
            if node.remaining.is_none() {
                self.ctx.set_global_alpha(0.5);
            }
            let pos = (node.sx, node.sy);
            self.draw_shadow(node.sx, node.sy, 17.0 * cam.zoom);
            let size = Sprite::DEPOSIT_WIDTH * cam.zoom;
            let drawn = Sprite::supply(node.kind, node.remaining).is_some_and(|sprite| {
                self.atlas
                    .draw(&self.ctx, sprite, pos, (size, size * 0.9), 0.8)
            });
            if !drawn && let Some(mesh) = self.meshes.get(MeshKey::Resource(node.kind)) {
                self.draw_mesh(mesh, node.tile_x, node.tile_y, None, cam);
            }
            if gathering && let Some(remaining) = node.remaining {
                self.deposit_count(pos, node.kind, remaining);
            } else {
                self.commodity_pin(pos, cam, "#ffe1a0");
            }
            self.ctx.set_global_alpha(1.);
        }
    }

    fn draw_entities(
        &self,
        world: &World,
        scene: &FrameScene,
        cam: &IsoCamera,
        viewer: FactionId,
        battle: &BattleView,
    ) {
        let attrition = world.attrition_field();
        let time = self.animation(world, battle);
        for layer in scene.layers(cam) {
            use crate::scene::Layer;
            match layer {
                Layer::Building(b) => self.draw_building(time, b, cam),
                Layer::Unit(u) => {
                    let status = (u.owner == viewer).then(|| attrition.status(&world.units[&u.id]));
                    self.draw_unit(world, u, cam, status, battle);
                }
                Layer::Obscured(u) => self.show_obscured(u, cam, battle),
            }
        }
    }

    fn draw_unit(
        &self,
        world: &World,
        u: &DrawableUnit,
        cam: &IsoCamera,
        status: Option<AttritionState>,
        battle: &BattleView,
    ) {
        self.draw_shadow(u.sx, u.sy, 5.0 * cam.zoom);
        if let Some(status) = status {
            self.draw_attrition_marker(status, (u.sx, u.sy), cam.zoom);
        }
        trace_ellipse(&self.ctx, u.sx, u.sy, 5.2 * cam.zoom, 2.5 * cam.zoom);
        self.ctx.set_stroke_style_str(&faction_color(u.owner));
        self.ctx.set_line_width(f64::from(cam.zoom).max(1.3));
        self.ctx.stroke();
        if u.selected {
            self.draw_selection_ring(u.sx, u.sy, 9.0 * cam.zoom);
        }
        let key = Self::actor_mesh(world, u);
        if !self.draw_unit_sprite(world, u, key, cam, battle)
            && let Some(mesh) = self.meshes.get(key)
        {
            let tint = faction_rgb(u.owner);
            self.draw_mesh(mesh, u.tile_x, u.tile_y, Some(tint), cam);
        }
        self.vitals(world, u, cam.zoom, battle);
    }

    fn actor_mesh(world: &World, unit: &DrawableUnit) -> MeshKey {
        if unit.kind == UnitKind::Merchant
            && world
                .merchant_assignment(unit.id)
                .is_some_and(|(_, stage)| stage == MerchantDeployment::Trading)
        {
            MeshKey::TradePost
        } else {
            MeshKey::Unit(unit.kind)
        }
    }

    fn draw_attrition_marker(&self, status: AttritionState, (x, y): (f32, f32), zoom: f32) {
        let color = match status {
            AttritionState::Safe => return,
            AttritionState::Exposed => "#f05a45",
            AttritionState::Supplied => "#73d9bd",
        };
        trace_ellipse(&self.ctx, x, y, 11.0 * zoom, 5.5 * zoom);
        self.ctx.set_stroke_style_str(color);
        self.ctx.set_line_width(3.0 * f64::from(zoom));
        self.ctx.stroke();
    }

    fn draw_placement_ghost(&self, ghost: PlacementGhost, cam: &IsoCamera) {
        let (sx, sy) = cam.tile_to_screen(ghost.tile.0 as f32 + 0.5, ghost.tile.1 as f32 + 0.5);
        let (hw, hh) = cam.tile_half_size();
        let ctx = &self.ctx;
        trace_diamond(ctx, sx, sy, hw * 1.4, hh * 1.4);
        ctx.set_fill_style_str(if ghost.valid {
            "rgba(34,197,94,0.35)"
        } else {
            "rgba(239,68,68,0.4)"
        });
        ctx.fill();
        let (w, h) = Sprite::dimensions(ghost.kind);
        ctx.set_global_alpha(0.63);
        let drawn = self.atlas.draw(
            ctx,
            ghost.sprite,
            (sx, sy),
            (w * cam.zoom, h * cam.zoom),
            Sprite::BUILDING_ANCHOR,
        );
        ctx.set_global_alpha(1.0);
        if !drawn && let Some(mesh) = self.meshes.get(MeshKey::Building(ghost.kind)) {
            let tint = if ghost.valid {
                Rgb::new(74, 222, 128)
            } else {
                Rgb::new(248, 113, 113)
            };
            self.draw_mesh(
                mesh,
                ghost.tile.0 as f32 + 0.5,
                ghost.tile.1 as f32 + 0.5,
                Some(tint),
                cam,
            );
        }
    }

    fn draw_select_rect(&self, rect: SelectRect) {
        let (x0, y0, x1, y1) = rect.normalized();
        let ctx = &self.ctx;
        ctx.set_fill_style_str("rgba(59,130,246,0.18)");
        ctx.fill_rect(
            f64::from(x0),
            f64::from(y0),
            f64::from(x1 - x0),
            f64::from(y1 - y0),
        );
        ctx.set_stroke_style_str("#60a5fa");
        ctx.set_line_width(1.5);
        ctx.stroke_rect(
            f64::from(x0),
            f64::from(y0),
            f64::from(x1 - x0),
            f64::from(y1 - y0),
        );
    }

    fn draw_shadow(&self, sx: f32, sy: f32, radius: f32) {
        self.ground.shadow(&self.ctx, sx, sy, radius);
    }

    fn draw_selection_ring(&self, sx: f32, sy: f32, radius: f32) {
        let ctx = &self.ctx;
        trace_ellipse(ctx, sx, sy, radius, radius * 0.5);
        ctx.set_stroke_style_str("#ffffff");
        ctx.set_line_width(1.8);
        ctx.stroke();
    }

    fn draw_mesh(
        &self,
        mesh: &Mesh,
        tile_x: f32,
        tile_y: f32,
        team_tint: Option<Rgb>,
        cam: &IsoCamera,
    ) {
        let mut tris: Vec<_> = mesh
            .triangles
            .iter()
            .map(|tri| {
                let points = tri
                    .verts
                    .map(|v| cam.project_3d(tile_x, tile_y, v.x, v.y, v.z));
                let depth: f32 = tri.verts.iter().map(|v| v.x + v.z + v.y * 0.5).sum();
                let base = tri.paint.resolve(team_tint);
                (depth, points, base.shaded(tri.normal, SUN_DIR))
            })
            .collect();
        tris.sort_by(|a, b| a.0.total_cmp(&b.0));

        let ctx = &self.ctx;
        for (_, pts, color) in tris {
            ctx.begin_path();
            ctx.move_to(f64::from(pts[0].0), f64::from(pts[0].1));
            ctx.line_to(f64::from(pts[1].0), f64::from(pts[1].1));
            ctx.line_to(f64::from(pts[2].0), f64::from(pts[2].1));
            ctx.close_path();
            ctx.set_fill_style_str(&color.to_css());
            ctx.fill();
        }
    }
}

struct TileStamp {
    x: i32,
    y: i32,
    sx: f32,
    sy: f32,
    hw: f32,
    hh: f32,
}

fn reach_radii(cam: &IsoCamera, distance: i32) -> (f32, f32) {
    let (hw, hh) = cam.tile_half_size();
    let radius = distance as f32 / rise_core::FIXED_SCALE as f32 * std::f32::consts::SQRT_2;
    (hw * radius, hh * radius)
}

fn trace_diamond(ctx: &CanvasRenderingContext2d, sx: f32, sy: f32, hw: f32, hh: f32) {
    ctx.begin_path();
    append_diamond(ctx, sx, sy, hw, hh);
}

fn append_diamond(ctx: &CanvasRenderingContext2d, sx: f32, sy: f32, hw: f32, hh: f32) {
    ctx.move_to(f64::from(sx), f64::from(sy - hh));
    ctx.line_to(f64::from(sx + hw), f64::from(sy));
    ctx.line_to(f64::from(sx), f64::from(sy + hh));
    ctx.line_to(f64::from(sx - hw), f64::from(sy));
    ctx.close_path();
}

fn trace_ellipse(ctx: &CanvasRenderingContext2d, sx: f32, sy: f32, rx: f32, ry: f32) {
    ctx.begin_path();
    if let Err(err) = ctx.ellipse(
        f64::from(sx),
        f64::from(sy),
        f64::from(rx),
        f64::from(ry),
        0.0,
        0.0,
        TAU,
    ) {
        web_sys::console::error_1(&err);
    }
}

fn draw_hp_bar(ctx: &CanvasRenderingContext2d, cx: f32, y: f32, width: f32, ratio: f32) {
    let x = f64::from(cx - width * 0.5);
    let y = f64::from(y);
    let w = f64::from(width);
    ctx.set_fill_style_str("#111827");
    ctx.fill_rect(x, y, w, 3.5);
    ctx.set_fill_style_str(if ratio > 0.5 { "#22c55e" } else { "#ef4444" });
    ctx.fill_rect(x, y, w * f64::from(ratio), 3.5);
}
